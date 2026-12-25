//! The camera other programs see, "DeckStudio Webcam". Windows' Frame Server service loads this DLL
//! (as Local Service) and asks it for pictures; it gets them from the plugin process, already in the
//! size the program wants, and shows a waiting picture when there are none. It never touches what
//! comes from the phone: decoding happens in the plugin, with the user's own rights.

pub mod link;
pub mod waiting;

#[cfg(windows)]
pub mod com;
