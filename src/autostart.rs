//! Starting Sonibar when the user logs in.
//!
//! Each platform has its own place for this: a Launch Agent on macOS, the
//! current user's `Run` registry key on Windows, and an XDG autostart entry
//! on Linux. None of them needs administrator rights.

use anyhow::{Context as _, Result, anyhow};
use auto_launch::{
    AutoLaunch, AutoLaunchBuilder, LinuxLaunchMode, MacOSLaunchMode, WindowsEnableMode,
};

/// The name the entry is registered under.
const NAME: &str = "Sonibar";

/// Turns starting at login on or off.
///
/// Turning it on always rewrites the entry, so it follows the app if it has
/// been moved since it was last registered.
pub fn set(enabled: bool) -> Result<()> {
    let launcher = launcher()?;
    if enabled {
        launcher
            .enable()
            .context("could not register Sonibar to start at login")
    } else if launcher.is_enabled().unwrap_or(true) {
        launcher
            .disable()
            .context("could not stop Sonibar starting at login")
    } else {
        Ok(())
    }
}

/// Whether the system currently has Sonibar set to start at login.
pub fn is_enabled() -> bool {
    launcher()
        .and_then(|launcher| launcher.is_enabled().map_err(Into::into))
        .unwrap_or(false)
}

fn launcher() -> Result<AutoLaunch> {
    // The running program itself: inside the app bundle on macOS, which is
    // what a Launch Agent needs to be pointed at.
    let program = std::env::current_exe().context("could not find where Sonibar is installed")?;
    let program = program
        .to_str()
        .ok_or_else(|| anyhow!("Sonibar's location is not valid UTF-8"))?;

    AutoLaunchBuilder::new()
        .set_app_name(NAME)
        .set_app_path(program)
        .set_macos_launch_mode(MacOSLaunchMode::LaunchAgent)
        .set_windows_enable_mode(WindowsEnableMode::CurrentUser)
        .set_linux_launch_mode(LinuxLaunchMode::XdgAutostart)
        .build()
        .context("could not set up start at login")
}
