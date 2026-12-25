//! The phone as a speaker: the encrypted phase of a `/audio` session.

use std::time::Duration;

use futures_util::{Sink, SinkExt, Stream, StreamExt};

use super::{
    AgentState, Authenticated, Channel, Incoming, Outgoing, error, handshake, send_encrypted,
    send_sealed,
};
use crate::crypto::FrameCipher;
use crate::protocol::{AUDIO_FRAME, ClientMessage, ErrorCode, ServerMessage};
use crate::speaker::{End, FRAME_MS, JoinError, ListenerKind, Next, write_pcm};

const UNSUPPORTED_TEXT: &str = "This computer cannot send its sound yet (Windows only)";
const OFF_TEXT: &str = "Phone audio is turned off in DeckStudio on the computer";

/// Runs one speaker session to completion: the handshake of `/ws`, then sound.
pub async fn run_audio_session<I, O>(state: &AgentState, mut incoming: I, mut outgoing: O)
where
    I: Stream<Item = Incoming> + Unpin,
    O: Sink<Outgoing> + Unpin,
{
    if let Some(auth) = handshake(state, true, &mut incoming, &mut outgoing).await {
        speak(state, auth, &mut incoming, &mut outgoing).await;
    }
    // A `speakerStop` may still be on its way.
    say_goodbye(incoming, outgoing).await;
}

/// Closes and reads on until the phone has answered: dropping a socket with unread messages resets
/// it, and what was sent last would be lost.
pub(super) async fn say_goodbye<I, O>(mut incoming: I, mut outgoing: O)
where
    I: Stream<Item = Incoming> + Unpin,
    O: Sink<Outgoing> + Unpin,
{
    let goodbye = async {
        if outgoing.close().await.is_ok() {
            while let Some(Incoming::Binary(_) | Incoming::Text(_)) = incoming.next().await {}
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(2), goodbye).await;
}

async fn speak<I, O>(state: &AgentState, auth: Authenticated, incoming: &mut I, outgoing: &mut O)
where
    I: Stream<Item = Incoming> + Unpin,
    O: Sink<Outgoing> + Unpin,
{
    let device_id = auth.device_id;
    let mut channel = Channel {
        rx: FrameCipher::new(auth.keys.c2s),
        tx: FrameCipher::new(auth.keys.s2c),
    };
    let kind = ListenerKind::Phone {
        device_id: device_id.clone(),
    };
    let joined = match state.speaker() {
        Some(hub) => hub.join(kind).map(|listener| (hub, listener)),
        None => Err(JoinError::Unsupported),
    };
    // Checked after joining: a revoke (or re-pairing) before that found nothing to end.
    if !state
        .devices
        .get(&device_id)
        .is_some_and(|d| d.token == auth.token)
    {
        tracing::info!("device {device_id} was revoked during the handshake");
        return;
    }
    let welcome = ServerMessage::Welcome {
        agent_name: state.agent_name.clone(),
        agent_version: state.agent_version.clone(),
        agent_id: state.devices.agent_id(),
    };
    if !send_encrypted(state, &mut channel.tx, outgoing, &welcome).await {
        return;
    }
    let (hub, mut listener) = match joined {
        Ok(joined) => joined,
        Err(e @ (JoinError::Unsupported | JoinError::Off)) => {
            let off = e == JoinError::Off;
            let text = if off { OFF_TEXT } else { UNSUPPORTED_TEXT };
            let e = error(ErrorCode::Unavailable, text);
            send_encrypted(state, &mut channel.tx, outgoing, &e).await;
            return;
        }
        Err(JoinError::SentAway) => {
            return stay_away(state, &mut channel, outgoing, &device_id).await;
        }
        Err(JoinError::Closed | JoinError::Full) => return,
    };
    let format = ServerMessage::Speaker {
        sample_rate: deckstudio_audio::SAMPLE_RATE,
        channels: deckstudio_audio::CHANNELS,
        frame_ms: FRAME_MS,
    };
    if !send_encrypted(state, &mut channel.tx, outgoing, &format).await {
        return;
    }

    let idle = tokio::time::sleep(state.idle_timeout);
    tokio::pin!(idle);
    let mut plain = Vec::new();
    loop {
        tokio::select! {
            biased;
            () = &mut idle => return,
            frame = incoming.next() => {
                let Some(Incoming::Binary(bytes)) = frame else { return };
                let Ok(message) = channel.rx.open(&bytes) else {
                    tracing::warn!("device {device_id}: bad encrypted frame; closing its speaker");
                    return;
                };
                idle.as_mut().reset(tokio::time::Instant::now() + state.idle_timeout);
                let reply = match serde_json::from_slice::<ClientMessage>(&message) {
                    Ok(ClientMessage::Ping { t }) => ServerMessage::Pong { t },
                    _ => error(ErrorCode::BadMessage, "a speaker only sends ping"),
                };
                if !send_encrypted(state, &mut channel.tx, outgoing, &reply).await {
                    return;
                }
            }
            next = listener.next() => match next {
                Next::Frame(frame) => {
                    plain.clear();
                    plain.push(AUDIO_FRAME);
                    write_pcm(&frame, hub.volume(&device_id), &mut plain);
                    if !send_sealed(state, &mut channel.tx, outgoing, &plain).await {
                        return;
                    }
                }
                Next::End(End::Asked) => {
                    return stay_away(state, &mut channel, outgoing, &device_id).await;
                }
                Next::End(End::Dropped) => return,
            },
        }
    }
}

/// Tells the phone that its user's computer sent it away. If that does not get through, the hub
/// remembers it for when the phone comes back by itself.
async fn stay_away<O>(state: &AgentState, channel: &mut Channel, outgoing: &mut O, device_id: &str)
where
    O: Sink<Outgoing> + Unpin,
{
    let stop = ServerMessage::SpeakerStop {};
    if send_encrypted(state, &mut channel.tx, outgoing, &stop).await
        && let Some(hub) = state.speaker()
    {
        hub.told_to_stay_away(device_id);
    }
}
