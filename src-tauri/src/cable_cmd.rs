//! VB-CABLE, which the microphone plugin needs and the Windows installer brings.

use deckstudio_cable::Cable;

use crate::deck_cmd::blocking;

#[tauri::command]
pub fn cable() -> &'static str {
    match deckstudio_cable::cable() {
        Cable::Missing => "missing",
        Cable::Bundled => "bundled",
        Cable::Restart => "restart",
        Cable::Installed => "installed",
    }
}

/// Runs the setup that came with the app, and no other: the page does not say which.
#[tauri::command]
pub async fn install_cable() -> Result<(), String> {
    blocking(deckstudio_cable::install).await
}

/// The exit code for the installer (`installer-hooks.nsh`), which runs this program with one of
/// two arguments; `None` for everybody else.
pub fn answer_installer(mut args: impl Iterator<Item = String>) -> Option<i32> {
    let good = match args.next()?.as_str() {
        "--vb-cable=installed" => deckstudio_cable::cable().is_installed(),
        "--vb-cable=install" => deckstudio_cable::install().is_ok(),
        _ => return None,
    };
    Some(i32::from(!good))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_installer_is_answered() {
        let answer = |args: &[&str]| answer_installer(args.iter().map(|a| (*a).to_owned()));
        assert_eq!(answer(&[]), None);
        assert_eq!(answer(&["--autostart"]), None);
        let installed = deckstudio_cable::cable().is_installed();
        let code = Some(i32::from(!installed));
        assert_eq!(answer(&["--vb-cable=installed"]), code);
    }
}
