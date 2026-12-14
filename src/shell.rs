//! Registers Previ in Windows "Open with" for .pdf files (per user, no admin rights).
//! Runs from Velopack's install/update hooks; does nothing on other platforms.

#[cfg(windows)]
pub fn register() {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let Ok(exe) = std::env::current_exe() else { return };
    let exe = exe.to_string_lossy().to_string();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let r = (|| -> std::io::Result<()> {
        let (prog, _) = hkcu.create_subkey(r"Software\Classes\Previ.PDF")?;
        prog.set_value("", &"PDF Document")?;
        let (icon, _) = prog.create_subkey("DefaultIcon")?;
        icon.set_value("", &format!("\"{exe}\",0"))?;
        let (cmd, _) = prog.create_subkey(r"shell\open\command")?;
        cmd.set_value("", &format!("\"{exe}\" \"%1\""))?;
        let (ext, _) = hkcu.create_subkey(r"Software\Classes\.pdf\OpenWithProgids")?;
        ext.set_value("Previ.PDF", &"")?;
        let (app, _) = hkcu.create_subkey(r"Software\Classes\Applications\previ.exe")?;
        app.set_value("FriendlyAppName", &"Previ")?;
        let (st, _) = app.create_subkey("SupportedTypes")?;
        st.set_value(".pdf", &"")?;
        let (ac, _) = app.create_subkey(r"shell\open\command")?;
        ac.set_value("", &format!("\"{exe}\" \"%1\""))?;
        // registered-application capabilities, so Previ shows up in Settings → Default apps
        let (cap, _) = hkcu.create_subkey(r"Software\Previ\Capabilities")?;
        cap.set_value("ApplicationName", &"Previ")?;
        cap.set_value("ApplicationDescription", &"A fast, lightweight PDF viewer and editor")?;
        cap.set_value("ApplicationIcon", &format!("\"{exe}\",0"))?;
        let (fa, _) = cap.create_subkey("FileAssociations")?;
        fa.set_value(".pdf", &"Previ.PDF")?;
        let (reg, _) = hkcu.create_subkey(r"Software\RegisteredApplications")?;
        reg.set_value("Previ", &r"Software\Previ\Capabilities")?;
        Ok(())
    })();
    let _ = r;
}

#[cfg(windows)]
pub fn unregister() {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let _ = hkcu.delete_subkey_all(r"Software\Classes\Previ.PDF");
    let _ = hkcu.delete_subkey_all(r"Software\Classes\Applications\previ.exe");
    let _ = hkcu.delete_subkey_all(r"Software\Previ");
    if let Ok(k) = hkcu.open_subkey_with_flags(r"Software\RegisteredApplications", winreg::enums::KEY_WRITE) {
        let _ = k.delete_value("Previ");
    }
    if let Ok(k) = hkcu.open_subkey_with_flags(r"Software\Classes\.pdf\OpenWithProgids", winreg::enums::KEY_WRITE) {
        let _ = k.delete_value("Previ.PDF");
    }
}

/// True when Windows opens .pdf files with Previ.
#[cfg(windows)]
pub fn is_default() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pdf\UserChoice")
        .and_then(|k| k.get_value::<String, _>("ProgId"))
        .map(|p| p.eq_ignore_ascii_case("Previ.PDF") || p.to_ascii_lowercase().contains("previ.exe"))
        .unwrap_or(false)
}

/// Opens Windows' Default apps settings at Previ's page (Windows only lets the user pick the
/// default themselves). Makes sure Previ is registered first, also for portable copies.
#[cfg(windows)]
pub fn open_default_settings() {
    use std::os::windows::process::CommandExt;
    register();
    let _ = std::process::Command::new("cmd").args(["/C", "start", "", "ms-settings:defaultapps?registeredAppUser=Previ"]).creation_flags(0x0800_0000).spawn();
}

#[cfg(not(windows))]
pub fn is_default() -> bool {
    // only Windows asks; set PREVI_ASK_DEFAULT to see the prompt elsewhere while developing
    std::env::var("PREVI_ASK_DEFAULT").map(|v| v.is_empty()).unwrap_or(true)
}
#[cfg(not(windows))]
pub fn open_default_settings() {}

/// Previ's small settings folder (%APPDATA%\Previ on Windows).
pub fn config_dir() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("XDG_CONFIG_HOME")).map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))?;
    Some(base.join("Previ"))
}
fn flag_path(name: &str) -> Option<std::path::PathBuf> {
    config_dir().map(|d| d.join(name))
}
pub fn flag(name: &str) -> bool {
    flag_path(name).map(|p| p.exists()).unwrap_or(false)
}
pub fn set_flag(name: &str) {
    if let Some(p) = flag_path(name) {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, b"1");
    }
}

#[cfg(not(windows))]
pub fn register() {}
#[cfg(not(windows))]
pub fn unregister() {}
