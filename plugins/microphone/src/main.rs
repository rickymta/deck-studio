//! `deckstudio-microphone`: started by DeckStudio, which talks to it over stdin and stdout.
//! With `--install` or `--uninstall` it sets up its driver instead.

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
    use std::io::{stdin, stdout};

    match std::env::args().nth(1).as_deref() {
        None => {}
        Some("--install") => return deckstudio_microphone::setup::install(),
        Some("--uninstall") => return deckstudio_microphone::setup::uninstall(),
        Some(other) => {
            // Ends the program if it is meant.
            deckstudio_microphone::setup::administrator(other);
            return Err(format!("unknown argument {other}"));
        }
    }
    // Half a plugin is worse than none: DeckStudio starts one that has ended again.
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        print(panic);
        std::process::exit(101);
    }));
    deckstudio_microphone::run::serve(
        stdin(),
        stdout().lock(),
        deckstudio_microphone::win::WindowsOutputs::default(),
        deckstudio_microphone::link::connect,
    )
}

#[cfg(not(windows))]
fn run() -> Result<(), String> {
    Err("The microphone plugin works on Windows only.".to_owned())
}
