//! The encrypted session loop: input, replies and server pushes, one writer per session.

use futures_util::{Sink, Stream, StreamExt};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

use super::{AgentState, Channel, Incoming, Outgoing, error, send_encrypted};
use crate::dashboard::{DashboardError, DashboardEvent};
use crate::dispatcher::{DeviceSession, DispatchError};
use crate::history::HISTORY_INTERVAL_MS;
use crate::protocol::{ClientMessage, ErrorCode, ServerMessage};
use crate::push::Mailbox;

#[allow(clippy::too_many_arguments)]
pub(super) async fn session_loop<I, O>(
    state: &AgentState,
    cancel: &CancellationToken,
    mailbox: &Mailbox,
    device_id: &str,
    session: &mut DeviceSession,
    channel: &mut Channel,
    incoming: &mut I,
    outgoing: &mut O,
) where
    I: Stream<Item = Incoming> + Unpin,
    O: Sink<Outgoing> + Unpin,
{
    if cancel.is_cancelled() {
        return;
    }
    // Subscribe before reading the state below, so a change in between is delivered
    // (at worst twice) and never missed.
    let mut dash = state.dashboard.subscribe();
    let welcome = ServerMessage::Welcome {
        agent_name: state.agent_name.clone(),
        agent_version: state.agent_version.clone(),
        agent_id: state.devices.agent_id(),
    };
    let layout = ServerMessage::Layout(state.page.to_message());
    if !send_encrypted(state, &mut channel.tx, outgoing, &welcome).await
        || !send_encrypted(state, &mut channel.tx, outgoing, &layout).await
    {
        return;
    }
    // Order after the layout: slides, weather (if known), agenda. Nothing is pushed before
    // `welcome`: this loop is the only sender and it starts here.
    mailbox.take_weather();
    if !send_encrypted(state, &mut channel.tx, outgoing, &slides_message(state)).await {
        return;
    }
    if let Some(w) = state.latest_weather()
        && !send_encrypted(state, &mut channel.tx, outgoing, &ServerMessage::Weather(w)).await
    {
        return;
    }
    if !send_encrypted(state, &mut channel.tx, outgoing, &agenda_message(state)).await {
        return;
    }
    // A silent peer (no FIN, e.g. Wi-Fi dropped) is treated as closed. Only phone messages
    // reset the idle timer; pushes do not.
    let idle = tokio::time::sleep(state.idle_timeout);
    tokio::pin!(idle);
    let mut dash_open = true;
    loop {
        let mut out: Vec<ServerMessage> = Vec::new();
        tokio::select! {
            biased;
            () = &mut idle => return,
            frame = incoming.next() => {
                let Some(frame) = frame else { return };
                idle.as_mut().reset(tokio::time::Instant::now() + state.idle_timeout);
                let bytes = match frame {
                    Incoming::Closed => return,
                    Incoming::Text(_) => {
                        tracing::warn!("device {device_id}: text frame in encrypted phase; closing");
                        return;
                    }
                    Incoming::Binary(bytes) => bytes,
                };
                // Replayed, reordered, truncated or tampered frames all fail here and end the session.
                let plain = match channel.rx.open(&bytes) {
                    Ok(plain) => plain,
                    Err(e) => {
                        tracing::warn!("device {device_id}: bad encrypted frame ({e}); closing");
                        return;
                    }
                };
                // Revoked while frames were buffered: do not act on them.
                if cancel.is_cancelled() {
                    return;
                }
                match serde_json::from_slice::<ClientMessage>(&plain) {
                    Err(e) => out.push(error(ErrorCode::BadMessage, &format!("invalid message: {e}"))),
                    Ok(msg) => {
                        let is_todo = matches!(msg, ClientMessage::TodoSet { .. });
                        let reply = handle_message(state, mailbox, session, msg);
                        // A rejected todoSet leaves the phone's optimistic tick behind:
                        // follow the error with the real agenda so it reverts.
                        let failed = is_todo && reply.is_some();
                        out.extend(reply);
                        if failed {
                            out.push(agenda_message(state));
                        }
                    }
                }
            }
            () = mailbox.notified() => {
                if mailbox.take_weather() {
                    out.push(match state.latest_weather() {
                        Some(w) => ServerMessage::Weather(w),
                        None => ServerMessage::WeatherClear {},
                    });
                }
                if let Some(s) = mailbox.take_stats() {
                    out.push(ServerMessage::Stats(s));
                }
            }
            ev = dash.recv(), if dash_open => match ev {
                Ok(DashboardEvent::Agenda) => out.push(agenda_message(state)),
                Ok(DashboardEvent::Slides) => out.push(slides_message(state)),
                Ok(DashboardEvent::Place) => {}
                // Missed some events: the current state covers them all.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    out.push(slides_message(state));
                    out.push(agenda_message(state));
                }
                Err(broadcast::error::RecvError::Closed) => dash_open = false,
            },
        }
        for msg in &out {
            // Revoked meanwhile (the outer select may not have been polled yet).
            if cancel.is_cancelled() || !send_encrypted(state, &mut channel.tx, outgoing, msg).await
            {
                return;
            }
        }
    }
}

fn slides_message(state: &AgentState) -> ServerMessage {
    ServerMessage::Slides {
        order: state.dashboard.enabled_order(),
    }
}

fn agenda_message(state: &AgentState) -> ServerMessage {
    ServerMessage::Agenda {
        todos: state.dashboard.todos(),
    }
}

fn handle_message(
    state: &AgentState,
    mailbox: &Mailbox,
    session: &mut DeviceSession,
    msg: ClientMessage,
) -> Option<ServerMessage> {
    let result = match msg {
        ClientMessage::Hello { .. } | ClientMessage::Pair { .. } | ClientMessage::Auth { .. } => {
            return Some(error(ErrorCode::BadMessage, "already greeted"));
        }
        ClientMessage::Ping { t } => return Some(ServerMessage::Pong { t }),
        ClientMessage::Press { button_id, .. } => state.dispatcher.press(session, &button_id),
        ClientMessage::Release { button_id, .. } => state.dispatcher.release(session, &button_id),
        ClientMessage::Cancel { button_id, .. } => {
            state.dispatcher.cancel(session, &button_id);
            return None;
        }
        // Wired up in a later task.
        ClientMessage::IconGet { .. } => {
            return Some(error(ErrorCode::BadMessage, "icons are not available"));
        }
        ClientMessage::Subscribe { stats } => {
            // The history goes out once, on the off -> on edge, before any `stats`
            // (this loop is the only sender and sends the reply first).
            let was = mailbox.set_subscribed(stats);
            return (stats && !was).then(|| ServerMessage::StatsHistory {
                interval_ms: HISTORY_INTERVAL_MS,
                points: state
                    .history
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .points(),
            });
        }
        // Success is announced by the `Agenda` event, to every session including this one.
        ClientMessage::TodoSet { id, done } => {
            return match state.dashboard.set_done(&id, done) {
                Ok(()) => None,
                Err(DashboardError::NotFound) => Some(error(
                    ErrorCode::BadMessage,
                    &format!("unknown todo `{id}`"),
                )),
                Err(e) => {
                    tracing::warn!("cannot update todo: {e}");
                    Some(error(ErrorCode::BadMessage, "cannot update the todo"))
                }
            };
        }
    };
    match result {
        Ok(()) => None,
        Err(DispatchError::UnknownButton(id)) => Some(error(
            ErrorCode::UnknownButton,
            &format!("unknown button `{id}`"),
        )),
        Err(DispatchError::Input(e)) => {
            tracing::warn!("input backend error: {e}");
            None
        }
    }
}
