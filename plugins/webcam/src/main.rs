//! `deckstudio-webcam`: started by DeckStudio, which talks to it over stdin and stdout.
//! With `--install` or `--uninstall` it sets up the camera driver instead.

use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn run() -> Result<(), String> {
    use deckstudio_webcam::win::{run, setup};

    match std::env::args().nth(1).as_deref() {
        None => run::run(),
        Some("--install") => setup::install(),
        Some("--uninstall") => setup::uninstall(),
        Some(other) => Err(format!("unknown argument {other}")),
    }
}

#[cfg(not(windows))]
fn run() -> Result<(), String> {
    Err("The webcam plugin works on Windows 11 only.".to_owned())
}
