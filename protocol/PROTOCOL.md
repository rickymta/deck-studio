# DeckStudio protocol v1

JSON text frames over WebSocket at `GET /ws` (default port `8787`, override with
`DECKSTUDIO_PORT`). Every message has a `type` field; field names are camelCase.
`PROTOCOL_VERSION = 1`. Unknown `type` values must be ignored by the phone app.

The files in [`fixtures/`](fixtures/) are the shared contract: both the Rust agent and the
Android app test against them (`client.*` = phone → agent, `server.*` = agent → phone).

## Messages

| Direction | `type` | Fields | Purpose |
|---|---|---|---|
| phone → agent | `hello` | `protocol`, `deviceId`, `appVersion`, `screen {width,height}` | First message after connecting |
| phone → agent | `press` | `buttonId` | Finger down on a button |
| phone → agent | `release` | `buttonId` | Finger up on the same button that was pressed |
| phone → agent | `ping` | `t` | Latency probe |
| agent → phone | `welcome` | `agentName`, `agentVersion` | Reply to an accepted `hello` |
| agent → phone | `layout` | `pageId`, `rows`, `cols`, `buttons[]` | Grid to render |
| agent → phone | `pong` | `t` | Reply to `ping` |
| agent → phone | `error` | `code`, `message` | Request rejected; connection stays open, except for handshake errors (see below) |

`error.code` is one of `unsupportedProtocol`, `helloRequired`, `badMessage`, `unknownButton`.

The handshake errors `unsupportedProtocol` and `helloRequired` are followed by the agent closing
the connection. Every other error keeps it open. The agent answers an unknown `type`, malformed
JSON, a binary frame or a second `hello` with `badMessage` and keeps the connection.

Each entry of `layout.buttons` has `id`, `slot`, `label`, `bg`, `fg` (colors as `#RRGGBB`).

## Flow

```
phone                          agent
  | -- hello ------------------> |
  | <------------------ welcome - |
  | <-------------------- layout- |
  | -- press {buttonId} --------> |   (agent acts; `hold` mode keeps keys down)
  | -- release {buttonId} ------> |
  | -- ping {t} ----------------> |
  | <---------------- pong {t} -- |
```

## Rules

- `slot` is 0-based and counted row by row: `slot = row * cols + col`, and `slot < rows * cols`.
- `ping` is sent by the phone. `t` is the sender's clock in milliseconds and is returned
  unchanged in `pong`, so the phone computes round-trip time against its own clock.
- `release` goes to the button that was pressed, never to whatever is under the finger on lift.
- Dropping the connection releases every key the agent is holding for that device.

## Connection lifetime

- **Hello timeout:** the phone must send `hello` within 5 s of connecting, or the agent closes the connection.
- **Idle timeout:** after the handshake the agent closes the session after 6 s without any
  application-level message and releases every key it holds. Clients must therefore send
  `{"type":"ping","t":...}` more often than that (the Android app sends one every 2 s).
- WebSocket control ping/pong frames do **not** count as activity; only JSON messages do.
