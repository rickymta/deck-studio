//! A phone and a plugin: the encrypted phase of a `/plugin/<id>` session. The agent opens and seals
//! the frames; what the plugin and the phone say to each other is not its business.

use futures_util::{Sink, Stream, StreamExt};

use super::audio::say_goodbye;
use super::{
    AgentState, Authenticated, Channel, Incoming, Outgoing, error, handshake, send_encrypted,
    send_sealed,
};
use crate::crypto::FrameCipher;
use crate::plugins::process::PhoneStream;
use crate::protocol::{ClientMessage, ErrorCode, ServerMessage};

/// First byte of a decrypted message that is plugin data and not JSON.
const PLUGIN_DATA: u8 = 0x01;

/// Runs one session to completion: the handshake of `/ws` without pairing, then the plugin's data.
pub async fn run_plugin_session<I, O>(
    state: &AgentState,
    plugin: &str,
    mut incoming: I,
    mut outgoing: O,
) where
    I: Stream<Item = Incoming> + Unpin,
    O: Sink<Outgoing> + Unpin,
{
    if let Some(auth) = handshake(state, false, &mut incoming, &mut outgoing).await {
        connect(state, plugin, auth, &mut incoming, &mut outgoing).await;
    }
    // The plugin's last word may still be on its way.
    say_goodbye(incoming, outgoing).await;
}

async fn connect<I, O>(
    state: &AgentState,
    plugin: &str,
    auth: Authenticated,
    incoming: &mut I,
    outgoing: &mut O,
) where
    I: Stream<Item = Incoming> + Unpin,
    O: Sink<Outgoing> + Unpin,
{
    let device_id = &auth.device_id;
    let Some(name) = state.devices.get(device_id).map(|d| d.name) else {
        return;
    };
    let stream = state
        .plugins
        .as_ref()
        .and_then(|plugins| plugins.open(plugin, device_id, &name));
    // Checked after opening: a revoke (or re-pairing) before that found nothing to end.
    if !state
        .devices
        .get(device_id)
        .is_some_and(|d| d.token == auth.token)
    {
        tracing::info!("device {device_id} was revoked during the handshake");
        return;
    }
    let mut channel = Channel {
        rx: FrameCipher::new(auth.keys.c2s),
        tx: FrameCipher::new(auth.keys.s2c),
    };
    let welcome = ServerMessage::Welcome {
        agent_name: state.agent_name.clone(),
        agent_version: state.agent_version.clone(),
        agent_id: state.devices.agent_id(),
    };
    if !send_encrypted(state, &mut channel.tx, outgoing, &welcome).await {
        return;
    }
    match stream {
        Some(stream) => pass_on(state, device_id, stream, &mut channel, incoming, outgoing).await,
        None => {
            let e = error(
                ErrorCode::Unavailable,
                "This plugin does not run on the computer",
            );
            send_encrypted(state, &mut channel.tx, outgoing, &e).await;
        }
    }
}

async fn pass_on<I, O>(
    state: &AgentState,
    device_id: &str,
    mut stream: PhoneStream,
    channel: &mut Channel,
    incoming: &mut I,
    outgoing: &mut O,
) where
    I: Stream<Item = Incoming> + Unpin,
    O: Sink<Outgoing> + Unpin,
{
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
                    tracing::warn!("device {device_id}: bad encrypted frame; closing its plugin session");
                    return;
                };
                idle.as_mut().reset(tokio::time::Instant::now() + state.idle_timeout);
                if let Some((&PLUGIN_DATA, data)) = message.split_first() {
                    if !stream.send(data) {
                        return;
                    }
                    continue;
                }
                let reply = match serde_json::from_slice::<ClientMessage>(&message) {
                    Ok(ClientMessage::Ping { t }) => ServerMessage::Pong { t },
                    _ => error(ErrorCode::BadMessage, "only ping and plugin data come here"),
                };
                if !send_encrypted(state, &mut channel.tx, outgoing, &reply).await {
                    return;
                }
            }
            data = stream.recv() => {
                let Some(data) = data else { return };
                plain.clear();
                plain.push(PLUGIN_DATA);
                plain.extend_from_slice(&data);
                if !send_sealed(state, &mut channel.tx, outgoing, &plain).await {
                    return;
                }
            }
        }
    }
}
