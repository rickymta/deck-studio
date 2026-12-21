//! Manual check: focus a text editor within 3 seconds; it should receive the text, then select all.

use std::{thread, time::Duration};

use deckstudio_core::input::InputBackend;
use deckstudio_core::keys::parse_chord;
use deckstudio_input::EnigoBackend;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let backend = EnigoBackend::new()?;
    println!("Focus a text editor now; typing starts in 3 seconds...");
    thread::sleep(Duration::from_secs(3));
    backend.type_text("Xin chào từ DeckStudio")?;

    let chord = parse_chord("ctrl+a")?;
    for m in &chord.modifiers {
        backend.key_down(*m)?;
    }
    backend.key_down(chord.key)?;
    backend.key_up(chord.key)?;
    for m in chord.modifiers.iter().rev() {
        backend.key_up(*m)?;
    }
    // Let the worker thread drain its queue before the process exits.
    thread::sleep(Duration::from_millis(500));
    Ok(())
}
