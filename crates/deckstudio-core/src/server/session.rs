//! The encrypted session loop: input, replies and server pushes, one writer per session.

use futures_util::{Sink, Stream, StreamExt};
use tokio::sync::{broadcast, watch};
use tokio_util::sync::CancellationToken;

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use super::{AgentEvent, AgentState, Channel, Incoming, Outgoing, error, now_ms, send_encrypted};
use crate::crypto::b64e;
use crate::dashboard::{DashboardError, DashboardEvent};
use crate::deck::Face;
use crate::dispatcher::{DeviceSession, DispatchError, Dispatcher, Nav};
use crate::history::HISTORY_INTERVAL_MS;
use crate::live::LiveSnapshot;
use crate::plugins::PLANNER;
use crate::protocol::{ClientMessage, ErrorCode, ServerMessage};
use crate::push::Mailbox;

#[allow(clippy::too_many_arguments)]
pub(super) async fn session_loop<I, O>(
    state: &AgentState,
    cancel: &CancellationToken,
    mailbox: &Arc<Mailbox>,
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
    let mut deck_events = state.deck.subscribe();
    let mut panel_events = state.panel.subscribe();
    let mut plugin_ids = state.plugins.as_ref().map(|p| p.ids());
    let mut planner_on = state.plugin_on(PLANNER);
    state.dispatcher.sync_page(session);
    let welcome = ServerMessage::Welcome {
        agent_name: state.agent_name.clone(),
        agent_version: state.agent_version.clone(),
        agent_id: state.devices.agent_id(),
    };
    // Same rule for the live state: subscribe first, then read what the layout shows.
    let mut live_rx = state.hub.subscribe();
    let mut live_open = true;
    // A `command` that failed (or timed out) is reported to the phones showing its button.
    let mut fail_rx = state.hub.subscribe_command_failures();
    let mut fail_open = true;
    let mut page_now = session.page_id.clone();
    // The live state the phone has been shown (by the layout or the last `state`).
    let mut shown = LiveSnapshot::default();
    let layout = layout_message(state, session, &mut shown);
    if !send_encrypted(state, &mut channel.tx, outgoing, &welcome).await {
        return;
    }
    if let Some(ids) = &mut plugin_ids {
        let ids = ids.borrow_and_update().clone();
        let message = ServerMessage::Plugins { ids };
        if !send_encrypted(state, &mut channel.tx, outgoing, &message).await {
            return;
        }
    }
    if !send_encrypted(state, &mut channel.tx, outgoing, &layout).await {
        return;
    }
    // Order after the layout: slides, panel, media and weather (if known), agenda, alerts.
    // Nothing is pushed before `welcome`: this loop is the only sender and it starts here.
    mailbox.take_media();
    mailbox.take_weather();
    if !send_encrypted(state, &mut channel.tx, outgoing, &slides_message(state)).await
        || !send_encrypted(state, &mut channel.tx, outgoing, &panel_message(state)).await
    {
        return;
    }
    if let Some(m) = media_message(state)
        && !send_encrypted(state, &mut channel.tx, outgoing, &m).await
    {
        return;
    }
    if let Some(w) = state.latest_weather()
        && !send_encrypted(state, &mut channel.tx, outgoing, &ServerMessage::Weather(w)).await
    {
        return;
    }
    if !send_encrypted(state, &mut channel.tx, outgoing, &agenda_message(state)).await
        || !send_encrypted(state, &mut channel.tx, outgoing, &alerts_message(state)).await
    {
        return;
    }
    // A silent peer (no FIN, e.g. Wi-Fi dropped) is treated as closed. Only phone messages
    // reset the idle timer; pushes do not.
    let idle = tokio::time::sleep(state.idle_timeout);
    tokio::pin!(idle);
    let mut dash_open = true;
    let mut deck_open = true;
    let mut panel_open = true;
    let mut flight: Option<Flight> = None;
    let mut queue: VecDeque<Queued> = VecDeque::new();
    // A deck change that arrived while the session state was away with an action.
    let mut relayout = false;
    // A hub change waits here until `live_due`, so one session sends at most one `state`
    // per `STATE_MIN_GAP`.
    let mut live_pending = false;
    let mut live_due = tokio::time::Instant::now();
    let mut last_state_at: Option<tokio::time::Instant> = None;
    loop {
        let mut out: Vec<ServerMessage> = Vec::new();
        if flight.is_none() {
            page_now.clone_from(&session.page_id);
        }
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
                    Ok(
                        msg @ (ClientMessage::Press { .. }
                        | ClientMessage::Release { .. }
                        | ClientMessage::Cancel { .. }
                        | ClientMessage::SetLevel { .. }
                        | ClientMessage::DeckPage { .. }),
                    ) => {
                        // Stamp now, on arrival: a `confirm` hold is timed by when the
                        // messages came in, not by when a busy session gets to them.
                        let arrived = state.dispatcher.now_ms();
                        // Strict order per session: one action at a time, the rest wait.
                        if flight.is_none() {
                            flight = Some(start_input(state, session, msg, arrived));
                        } else if coalesce_level(&mut queue, &msg) {
                            // Merged into the queued slider message: last value wins.
                        } else if queue.len() >= MAX_QUEUED_INPUT {
                            // Never drop a queued release silently: end the session instead
                            // (its drop releases whatever is held).
                            tracing::warn!("device {device_id}: input queue overflow; closing");
                            return;
                        } else {
                            queue.push_back(Queued { msg, at_ms: arrived });
                        }
                    }
                    Ok(msg) => {
                        let is_todo = matches!(msg, ClientMessage::TodoSet { .. });
                        let reply = handle_message(state, mailbox, device_id, msg);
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
                if mailbox.take_media_failed() {
                    out.push(error(ErrorCode::BadMessage, MEDIA_FAILED_TEXT));
                }
                if mailbox.take_speaker_start() {
                    out.push(ServerMessage::SpeakerStart {});
                }
                for (plugin, data) in mailbox.take_plugin_messages() {
                    out.push(ServerMessage::PluginMessage { plugin, data });
                }
                if mailbox.take_media() {
                    out.extend(media_message(state));
                }
                if mailbox.take_weather() {
                    out.push(match state.latest_weather() {
                        Some(w) => ServerMessage::Weather(w),
                        None => ServerMessage::WeatherClear {},
                    });
                }
                if let Some(s) = mailbox.take_stats() {
                    out.push(ServerMessage::Stats(s));
                }
                out.extend(mailbox.take_procs().map(ServerMessage::Procs));
            }
            done = async { flight.as_mut().expect("guarded").await }, if flight.is_some() => {
                flight = None;
                out.extend(finish_input(state, session, &mut shown, done));
                if relayout {
                    relayout = false;
                    state.dispatcher.release_all(session);
                    out.push(layout_message(state, session, &mut shown));
                }
                if let Some(next) = queue.pop_front() {
                    flight = Some(start_input(state, session, next.msg, next.at_ms));
                }
                // A slow action is not the phone being silent.
                idle.as_mut().reset(tokio::time::Instant::now() + state.idle_timeout);
            }
            ev = deck_events.recv(), if deck_open => match ev {
                // Saved deck (or missed events: the current deck covers them): let go of
                // everything held, then show the page again; a deleted page means `home`.
                Ok(()) | Err(broadcast::error::RecvError::Lagged(_)) if flight.is_some() => {
                    relayout = true;
                }
                Ok(()) | Err(broadcast::error::RecvError::Lagged(_)) => {
                    state.dispatcher.release_all(session);
                    out.push(layout_message(state, session, &mut shown));
                }
                Err(broadcast::error::RecvError::Closed) => deck_open = false,
            },
            ids = next_ids(&mut plugin_ids) => {
                let planner = ids.iter().any(|id| id == PLANNER);
                out.push(ServerMessage::Plugins { ids });
                // The deck and the pages have their own events.
                if std::mem::replace(&mut planner_on, planner) != planner {
                    out.push(agenda_message(state));
                    out.push(alerts_message(state));
                }
            }
            ev = panel_events.recv(), if panel_open => match ev {
                Ok(()) => out.push(panel_message(state)),
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    // The current panel covers the missed events and the ones still queued:
                    // skip those (before reading the panel) and send it once.
                    panel_events = panel_events.resubscribe();
                    out.push(panel_message(state));
                }
                Err(broadcast::error::RecvError::Closed) => panel_open = false,
            },
            changed = live_rx.changed(), if live_open && !live_pending => match changed {
                Ok(()) => {
                    live_pending = true;
                    let now = tokio::time::Instant::now();
                    live_due = last_state_at.map_or(now, |t| (t + STATE_MIN_GAP).max(now));
                }
                Err(_) => live_open = false,
            },
            // Not while an action runs: the session state (and so the page) is away with it.
            () = tokio::time::sleep_until(live_due), if live_pending && flight.is_none() => {
                live_pending = false;
                let now = live_rx.borrow_and_update().clone();
                let deck = state.deck.visible();
                let icons = &state.icons;
                let msg = deck.state_message(
                    &session.page_id,
                    &|face| icon_hash(icons, face),
                    &shown,
                    &now,
                );
                shown = now;
                if let Some(msg) = msg {
                    last_state_at = Some(tokio::time::Instant::now());
                    out.push(msg);
                }
            },
            failed = fail_rx.recv(), if fail_open => match failed {
                Ok(button_id) => {
                    if state.deck.visible().find_button(&page_now, &button_id).is_some() {
                        out.push(error(ErrorCode::BadMessage, COMMAND_FAILED_TEXT));
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => fail_open = false,
            },
            ev = dash.recv(), if dash_open => match ev {
                Ok(DashboardEvent::Agenda) => out.push(agenda_message(state)),
                Ok(DashboardEvent::Slides) => out.push(slides_message(state)),
                Ok(DashboardEvent::Alerts) => out.push(alerts_message(state)),
                Ok(DashboardEvent::Place) => {}
                // Missed some events: the current state covers them all.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    out.push(slides_message(state));
                    out.push(agenda_message(state));
                    out.push(alerts_message(state));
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

const COMMAND_FAILED_TEXT: &str = "The action failed on the computer";
const MEDIA_FAILED_TEXT: &str = "Media keys are not supported on this computer";

/// At most one `state` per session in this time (a burst of changes becomes one message).
const STATE_MIN_GAP: Duration = Duration::from_millis(50);

fn icon_hash(icons: &crate::icon_store::IconStore, face: &Face) -> Option<String> {
    match face {
        Face::Builtin { name } => icons.builtin_hash(name),
        _ => None,
    }
}

/// The layout of the page `session` is on (falls back to `home`, updating the session),
/// showing the live state of this moment; `shown` becomes that state.
fn layout_message(
    state: &AgentState,
    session: &mut DeviceSession,
    shown: &mut LiveSnapshot,
) -> ServerMessage {
    let deck = state.dispatcher.sync_page(session);
    let icons = &state.icons;
    let live = state.hub.snapshot();
    let mut layout = deck.to_layout(&session.page_id, &|face| icon_hash(icons, face), &live);
    layout.root.clone_from(&session.root);
    *shown = live;
    session.page_id.clone_from(&layout.page_id);
    ServerMessage::Layout(layout)
}

/// An input message waiting behind a slow action, with the agent-clock time it arrived.
struct Queued {
    msg: ClientMessage,
    at_ms: u64,
}

/// Most press/release/cancel messages kept waiting behind one slow action.
const MAX_QUEUED_INPUT: usize = 64;

/// A slider drag sends many `setLevel` and each one costs a blocking audio call: when the
/// newest queued message is a `setLevel` for the same button, `msg` replaces its value
/// instead of queueing (order against press/release is kept). True when merged.
fn coalesce_level(queue: &mut VecDeque<Queued>, msg: &ClientMessage) -> bool {
    let (
        ClientMessage::SetLevel {
            button_id,
            page_id,
            value,
        },
        Some(Queued {
            msg:
                ClientMessage::SetLevel {
                    button_id: last_button,
                    page_id: last_page,
                    value: last_value,
                },
            ..
        }),
    ) = (msg, queue.back_mut())
    else {
        return false;
    };
    if button_id != last_button || page_id != last_page {
        return false;
    }
    *last_value = *value;
    true
}

type Outcome = std::thread::Result<Result<Nav, DispatchError>>;

/// The session state while an action runs on the blocking pool. Whoever drops it without
/// handing it back (session cancelled, task never ran) releases every key it holds.
struct SessionGuard {
    state: Option<DeviceSession>,
    dispatcher: Arc<Dispatcher>,
}

impl SessionGuard {
    fn into_inner(mut self) -> DeviceSession {
        self.state.take().unwrap_or_default()
    }
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        if let Some(mut s) = self.state.take() {
            self.dispatcher.release_all(&mut s);
        }
    }
}

/// An action in flight: resolves with the session state and the action's outcome.
type Flight = tokio::sync::oneshot::Receiver<(SessionGuard, Outcome)>;

/// Starts a press/release/cancel/setLevel/deckPage on the blocking pool (actions may start programs or open
/// the audio device). The session state travels with it until [`finish_input`].
fn start_input(
    state: &AgentState,
    session: &mut DeviceSession,
    msg: ClientMessage,
    at_ms: u64,
) -> Flight {
    let dispatcher = state.dispatcher.clone();
    let mut guard = SessionGuard {
        state: Some(std::mem::take(session)),
        dispatcher: dispatcher.clone(),
    };
    let (done_tx, done_rx) = tokio::sync::oneshot::channel();
    tokio::task::spawn_blocking(move || {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            guard
                .state
                .as_mut()
                .map_or(Ok(Nav::Stay), |s| run_input(&dispatcher, s, msg, at_ms))
        }));
        // If the receiver is gone the guard comes back in `Err` and is dropped: keys released.
        let _ = done_tx.send((guard, outcome));
    });
    done_rx
}

/// Takes the session state back and turns the outcome into messages for the phone.
fn finish_input(
    state: &AgentState,
    session: &mut DeviceSession,
    shown: &mut LiveSnapshot,
    done: Result<(SessionGuard, Outcome), tokio::sync::oneshot::error::RecvError>,
) -> Vec<ServerMessage> {
    let outcome = match done {
        Ok((guard, outcome)) => {
            *session = guard.into_inner();
            outcome
        }
        Err(_) => {
            tracing::error!("input task ended without a result");
            return vec![error(ErrorCode::BadMessage, "the action failed")];
        }
    };
    let result = match outcome {
        Ok(result) => result,
        Err(_) => {
            tracing::error!("input action panicked");
            return vec![error(ErrorCode::BadMessage, "the action failed")];
        }
    };
    match result {
        Ok(Nav::Stay) => Vec::new(),
        Ok(Nav::Goto(_)) => {
            // Same rule as a deck save: nothing stays held across a page change.
            state.dispatcher.release_all(session);
            vec![layout_message(state, session, shown)]
        }
        Err(DispatchError::UnknownButton(id)) => vec![error(
            ErrorCode::UnknownButton,
            &format!("unknown button `{id}`"),
        )],
        Err(DispatchError::Input(e)) => {
            tracing::warn!("input backend error: {e}");
            Vec::new()
        }
        Err(DispatchError::BadMessage(text)) => vec![error(ErrorCode::BadMessage, &text)],
        Err(
            e @ (DispatchError::Media(_)
            | DispatchError::Launch(_)
            | DispatchError::Sound(_)
            | DispatchError::Obs(_)
            | DispatchError::System(_)
            | DispatchError::Command(_)
            | DispatchError::Power(_)
            | DispatchError::Brightness(_)),
        ) => {
            // The detail (paths, user names) stays on the computer.
            tracing::warn!("button action failed: {e}");
            let text = match e {
                DispatchError::Media(_) => MEDIA_FAILED_TEXT,
                DispatchError::Sound(_) => "Sound could not play",
                _ => COMMAND_FAILED_TEXT,
            };
            vec![error(ErrorCode::BadMessage, text)]
        }
    }
}

fn run_input(
    dispatcher: &Dispatcher,
    s: &mut DeviceSession,
    msg: ClientMessage,
    at_ms: u64,
) -> Result<Nav, DispatchError> {
    match msg {
        ClientMessage::Press { button_id, page_id } => dispatcher
            .press_at(s, page_id.as_deref(), &button_id, at_ms)
            .map(|()| Nav::Stay),
        ClientMessage::Release { button_id, page_id } => {
            dispatcher.release_at(s, page_id.as_deref(), &button_id, at_ms)
        }
        ClientMessage::Cancel { button_id, page_id } => {
            dispatcher.cancel(s, page_id.as_deref(), &button_id);
            Ok(Nav::Stay)
        }
        ClientMessage::SetLevel {
            button_id,
            page_id,
            value,
        } => dispatcher
            .set_level(s, page_id.as_deref(), &button_id, value)
            .map(|()| Nav::Stay),
        ClientMessage::DeckPage { page_id } => Ok(dispatcher.show_page(s, page_id)),
        _ => Ok(Nav::Stay),
    }
}

fn slides_message(state: &AgentState) -> ServerMessage {
    ServerMessage::Slides {
        order: state.dashboard.enabled_order(),
    }
}

/// What is playing, if known, with the position it has reached by now.
fn media_message(state: &AgentState) -> Option<ServerMessage> {
    let media = state.latest_media()?;
    Some(ServerMessage::Media(media.as_of(now_ms())))
}

fn panel_message(state: &AgentState) -> ServerMessage {
    ServerMessage::Panel(state.panel.visible().to_message())
}

fn agenda_message(state: &AgentState) -> ServerMessage {
    ServerMessage::Agenda {
        todos: if state.plugin_on(PLANNER) {
            state.dashboard.todos()
        } else {
            Vec::new()
        },
    }
}

/// The battery alerts are not part of the planner.
fn alerts_message(state: &AgentState) -> ServerMessage {
    let mut alerts = state.dashboard.alerts();
    alerts.todo_reminders &= state.plugin_on(PLANNER);
    ServerMessage::Alerts(alerts)
}

/// The next change of the plugins that run; never comes without plugins.
async fn next_ids(ids: &mut Option<watch::Receiver<Vec<String>>>) -> Vec<String> {
    if let Some(ids) = ids
        && ids.changed().await.is_ok()
    {
        return ids.borrow_and_update().clone();
    }
    std::future::pending().await
}

fn handle_message(
    state: &AgentState,
    mailbox: &Arc<Mailbox>,
    device_id: &str,
    msg: ClientMessage,
) -> Option<ServerMessage> {
    match msg {
        ClientMessage::Hello { .. } | ClientMessage::Pair { .. } | ClientMessage::Auth { .. } => {
            Some(error(ErrorCode::BadMessage, "already greeted"))
        }
        ClientMessage::Ping { t } => Some(ServerMessage::Pong { t }),
        // Handled by `handle_input` before this function is reached.
        ClientMessage::Press { .. }
        | ClientMessage::Release { .. }
        | ClientMessage::Cancel { .. }
        | ClientMessage::SetLevel { .. }
        | ClientMessage::DeckPage { .. } => None,
        ClientMessage::IconGet { hash } => Some(match state.icons.get(&hash) {
            Some(png) => ServerMessage::Icon {
                hash,
                png: b64e(&png),
            },
            None => error(ErrorCode::BadMessage, "unknown icon"),
        }),
        ClientMessage::Subscribe { stats, procs } => {
            mailbox.set_procs(procs);
            // The history goes out once, on the off -> on edge, before any `stats`
            // (this loop is the only sender and sends the reply first).
            let was = mailbox.set_subscribed(stats);
            (stats && !was).then(|| ServerMessage::StatsHistory {
                interval_ms: HISTORY_INTERVAL_MS,
                points: state.history_points(),
            })
        }
        ClientMessage::MediaCmd { cmd } => {
            // Fire and forget: pressing a key may block, and nothing waits for it. A failure
            // comes back through the mailbox.
            let dispatcher = state.dispatcher.clone();
            let mailbox = mailbox.clone();
            tokio::task::spawn_blocking(move || {
                if let Err(e) = dispatcher.media_cmd(cmd) {
                    tracing::warn!("media command failed: {e}");
                    mailbox.post_media_failed();
                }
            });
            None
        }
        ClientMessage::TodoSet { .. } if !state.plugin_on(PLANNER) => Some(error(
            ErrorCode::BadMessage,
            "To-dos are turned off on the computer",
        )),
        // Success is announced by the `Agenda` event, to every session including this one.
        ClientMessage::TodoSet { id, done } => match state.dashboard.set_done(&id, done) {
            Ok(()) => None,
            Err(DashboardError::NotFound) => Some(error(
                ErrorCode::BadMessage,
                &format!("unknown todo `{id}`"),
            )),
            Err(e) => {
                tracing::warn!("cannot update todo: {e}");
                Some(error(ErrorCode::BadMessage, "cannot update the todo"))
            }
        },
        ClientMessage::Battery { pct, charging } => {
            if pct > 100 {
                return Some(error(ErrorCode::BadMessage, "battery percent out of range"));
            }
            state.set_last_battery(pct, charging);
            state.emit(AgentEvent::Battery {
                device_id: device_id.to_owned(),
                pct,
                charging,
            });
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{Outcome, SessionGuard};
    use crate::deck::TargetOs;
    use crate::deck::default_deck;
    use crate::deck_store::DeckStore;
    use crate::dispatcher::{DeviceSession, Dispatcher, Nav};
    use crate::input::{InputEvent, RecordingBackend};
    use crate::keys::Key;
    use crate::launcher::RecordingLauncher;
    use deckstudio_sound::{AudioOut, Playing, SoundError, SoundPlayer, SoundStore};

    struct NoAudio;
    impl AudioOut for NoAudio {
        fn play(&self, _: &std::path::Path, _: f32) -> Result<Box<dyn Playing>, SoundError> {
            Err(SoundError::NoDevice)
        }
    }

    #[test]
    fn guard_releases_held_keys_when_the_receiver_is_dropped_unpolled() {
        let dir = tempfile::tempdir().unwrap();
        let backend = Arc::new(RecordingBackend::default());
        let dispatcher = Arc::new(Dispatcher::new(
            Arc::new(DeckStore::in_memory(default_deck(TargetOs::Windows))),
            backend.clone(),
            Arc::new(RecordingLauncher::default()),
            Arc::new(SoundPlayer::new(Arc::new(NoAudio))),
            Arc::new(SoundStore::open(dir.path().join("s")).unwrap()),
            Arc::new(crate::dispatcher::NoObs),
            Arc::new(deckstudio_audio::FakeAudio::new()),
            Arc::new(crate::live::LiveHub::new()),
        ));
        let mut s = DeviceSession::new("main");
        dispatcher.press(&mut s, None, "ptt").unwrap(); // hold: F13 down
        let guard = SessionGuard {
            state: Some(s),
            dispatcher,
        };
        let (tx, rx) = tokio::sync::oneshot::channel::<(SessionGuard, Outcome)>();
        assert!(tx.send((guard, Ok(Ok(Nav::Stay)))).is_ok());
        drop(rx); // the session future was dropped before polling the result
        assert_eq!(
            backend.events(),
            vec![InputEvent::Down(Key::F(13)), InputEvent::Up(Key::F(13))]
        );
    }
}
