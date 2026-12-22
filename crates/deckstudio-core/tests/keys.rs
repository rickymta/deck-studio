use deckstudio_core::keys::{Chord, Key, parse_chord};

#[test]
fn parses_modifiers_and_key() {
    assert_eq!(
        parse_chord("Ctrl+Shift+M").unwrap(),
        Chord {
            modifiers: vec![Key::Ctrl, Key::Shift],
            key: Key::Char('m')
        }
    );
}

#[test]
fn accepts_aliases() {
    assert_eq!(
        parse_chord("control + win + d").unwrap(),
        Chord {
            modifiers: vec![Key::Ctrl, Key::Meta],
            key: Key::Char('d')
        }
    );
    assert_eq!(
        parse_chord("cmd+alt+F13").unwrap(),
        Chord {
            modifiers: vec![Key::Meta, Key::Alt],
            key: Key::F(13)
        }
    );
}

#[test]
fn named_keys() {
    for (s, k) in [
        ("enter", Key::Enter),
        ("esc", Key::Escape),
        ("pageup", Key::PageUp),
        ("left", Key::Left),
        ("space", Key::Space),
        ("f24", Key::F(24)),
    ] {
        assert_eq!(
            parse_chord(s).unwrap(),
            Chord {
                modifiers: vec![],
                key: k
            },
            "{s}"
        );
    }
}

#[test]
fn single_modifier_is_the_key() {
    assert_eq!(
        parse_chord("ctrl").unwrap(),
        Chord {
            modifiers: vec![],
            key: Key::Ctrl
        }
    );
}

#[test]
fn rejects_bad_input() {
    for s in [
        "",
        "+",
        "ctrl+",
        "ctrl+ctrl+c",
        "f0",
        "f25",
        "ctrl+hello",
        "c+ctrl",
    ] {
        assert!(parse_chord(s).is_err(), "{s:?} should fail");
    }
}

#[test]
fn preset_punctuation_and_function_keys() {
    assert_eq!(
        parse_chord("ctrl+=").unwrap(),
        Chord {
            modifiers: vec![Key::Ctrl],
            key: Key::Char('=')
        }
    );
    assert_eq!(
        parse_chord("meta+-").unwrap(),
        Chord {
            modifiers: vec![Key::Meta],
            key: Key::Char('-')
        }
    );
    assert_eq!(
        parse_chord("meta+shift+4").unwrap(),
        Chord {
            modifiers: vec![Key::Meta, Key::Shift],
            key: Key::Char('4')
        }
    );
    assert_eq!(parse_chord("f11").unwrap().key, Key::F(11));
    assert_eq!(parse_chord("ctrl+meta+q").unwrap().key, Key::Char('q'));
}

#[test]
fn grave_key_parses() {
    assert_eq!(
        parse_chord("Ctrl+grave").unwrap(),
        Chord {
            modifiers: vec![Key::Ctrl],
            key: Key::Char('`')
        }
    );
    assert_eq!(
        parse_chord("Ctrl+`").unwrap(),
        parse_chord("ctrl+GRAVE").unwrap()
    );
}
