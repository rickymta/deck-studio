//! Wire protocol v2: JSON over WebSocket (`GET /ws`), discriminated by `type`.

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    pub width: u32,
    pub height: u32,
}

/// Messages sent by the phone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ClientMessage {
    Pair {
        device_id: String,
        device_name: String,
        nonce: String,
        proof: String,
    },
    Hello {
        protocol: u32,
        device_id: String,
        app_version: String,
        screen: Screen,
        /// Absent in phase-1 hellos; the protocol check rejects those first.
        #[serde(default)]
        nonce_c: String,
    },
    Auth {
        mac: String,
    },
    Press {
        button_id: String,
    },
    Release {
        button_id: String,
    },
    Ping {
        t: u64,
    },
}

/// Messages sent by the agent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ServerMessage {
    Paired {
        agent_id: String,
    },
    Challenge {
        nonce_s: String,
    },
    Welcome {
        agent_name: String,
        agent_version: String,
        agent_id: String,
    },
    Layout(LayoutMessage),
    Pong {
        t: u64,
    },
    Error {
        code: ErrorCode,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutMessage {
    pub page_id: String,
    pub rows: u8,
    pub cols: u8,
    pub buttons: Vec<ButtonView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ButtonView {
    pub id: String,
    pub slot: u16,
    pub label: String,
    pub bg: String,
    pub fg: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    UnsupportedProtocol,
    HelloRequired,
    BadMessage,
    UnknownButton,
    PairingFailed,
    UnknownDevice,
    AuthFailed,
}
