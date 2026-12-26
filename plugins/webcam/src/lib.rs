//! The webcam plugin of DeckStudio. A phone sends H.264, other programs see it as the camera
//! "DeckStudio Webcam". See "Webcam" in `protocol/PLUGINS.md`.
//!
//! ```text
//! phone ─ DeckStudio ─ stdin ─ app ─ backlog ─ decoder ─ screen ─ pipe ─ media source ─ programs
//!                                                         └─ preview ─ stdout ─ DeckStudio
//! ```

pub mod app;
pub mod backlog;
pub mod phone;
pub mod picture;
pub mod preview;
pub mod screen;
pub mod settings;

#[cfg(windows)]
pub mod win;
