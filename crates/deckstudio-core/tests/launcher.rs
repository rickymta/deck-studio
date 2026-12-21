use deckstudio_core::launcher::{Launcher, SystemLauncher};

#[test]
fn open_url_refuses_anything_but_http_urls() {
    for bad in [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "https://",
        "http://exa\u{200B}mple.com",
        " https://example.com",
        "calc.exe",
    ] {
        assert!(SystemLauncher.open_url(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn launch_rejects_empty_and_missing_targets() {
    assert!(SystemLauncher.launch("", &[]).is_err());
    assert!(SystemLauncher.launch("   ", &[]).is_err());
    let err = SystemLauncher
        .launch("/definitely/not/a/real/program", &["x".into()])
        .unwrap_err();
    assert!(err.contains("cannot start"), "{err}");
}

#[cfg(unix)]
#[test]
fn launch_passes_args_as_argv_not_through_a_shell() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("pwned");
    // With a shell, `; touch marker` would run. As argv entries it is just text.
    SystemLauncher
        .launch(
            "/bin/echo",
            &["hello; touch ".to_owned() + marker.to_str().unwrap()],
        )
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!marker.exists());
}
