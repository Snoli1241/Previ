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
    if let Ok(k) = hkcu.open_subkey_with_flags(r"Software\Classes\.pdf\OpenWithProgids", winreg::enums::KEY_WRITE) {
        let _ = k.delete_value("Previ.PDF");
    }
}

#[cfg(not(windows))]
pub fn register() {}
#[cfg(not(windows))]
pub fn unregister() {}
