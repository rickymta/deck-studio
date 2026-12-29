// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Some(code) = deckstudio_desktop_lib::answer_installer(std::env::args().skip(1)) {
        std::process::exit(code);
    }
    deckstudio_desktop_lib::run();
}
