//! Registers Previ in Windows "Open with" for .pdf files (per user, no admin rights).
//! Runs from Velopack's install/update hooks; does nothing on other platforms.

/// The PDF file-type icon shipped next to previ.exe. Its name changes when the artwork does, so
/// Windows' icon cache can't keep showing the old picture.
pub const FILE_ICON: &str = "previ-pdf-v2.ico";

/// Installed copies: make sure Windows points at this version's icon (repairs a missed update
/// hook or a stale association), without touching anything when it's already right.
#[cfg(windows)]
pub fn ensure_registered() {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let Ok(exe) = std::env::current_exe() else { return };
    if !exe.to_string_lossy().to_ascii_lowercase().contains("\\current\\") {
        return; // a dev build or portable copy: leave the system alone
    }
    let want = exe.with_file_name(FILE_ICON);
    let now: Option<String> = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Classes\Previ.PDF\DefaultIcon").and_then(|k| k.get_value("")).ok();
    if now.as_deref() != Some(&format!("{},0", want.display())) {
        register();
    }
}
#[cfg(not(windows))]
pub fn ensure_registered() {}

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
        // PDFs that open with Previ show a page with the Previ logo (pdf-file.ico ships next to
        // previ.exe); fall back to the app icon if it's missing
        let file_icon = std::path::Path::new(&exe).with_file_name(FILE_ICON);
        let (icon, _) = prog.create_subkey("DefaultIcon")?;
        if file_icon.exists() {
            icon.set_value("", &format!("{},0", file_icon.display()))?;
        } else {
            icon.set_value("", &format!("\"{exe}\",0"))?;
        }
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
    refresh_icons();
}

/// Tells Explorer that file associations changed, so new icons show without a restart.
#[cfg(windows)]
fn refresh_icons() {
    #[link(name = "shell32")]
    extern "system" {
        fn SHChangeNotify(event: i32, flags: u32, item1: *const std::ffi::c_void, item2: *const std::ffi::c_void);
    }
    const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
    // SAFETY: documented call with no items
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, 0, std::ptr::null(), std::ptr::null()) };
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
    refresh_icons();
}

/// True when Windows opens .pdf files with Previ. Asks Windows itself which program opens .pdf
/// (the same lookup Explorer uses), and also checks both places Windows 10/11 keep the choice.
#[cfg(windows)]
pub fn is_default() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    // 1. ask Windows
    #[link(name = "shlwapi")]
    extern "system" {
        fn AssocQueryStringW(flags: u32, str: u32, assoc: *const u16, extra: *const u16, out: *mut u16, out_len: *mut u32) -> i32;
    }
    const ASSOCSTR_EXECUTABLE: u32 = 2;
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let ext = wide(".pdf");
    let verb = wide("open");
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: valid, NUL-terminated inputs and an output buffer of `len` u16s
    let hr = unsafe { AssocQueryStringW(0, ASSOCSTR_EXECUTABLE, ext.as_ptr(), verb.as_ptr(), buf.as_mut_ptr(), &mut len) };
    if hr == 0 {
        let exe = String::from_utf16_lossy(&buf[..len.saturating_sub(1) as usize]).to_ascii_lowercase();
        if exe.ends_with("previ.exe") {
            return true;
        }
    }
    // 2. the registry: UserChoiceLatest (newer Windows 11, ProgId is a value or a subkey) and
    //    UserChoice (older)
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let base = r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pdf";
    let is_previ = |p: &str| {
        let p = p.to_ascii_lowercase();
        p == "previ.pdf" || p.contains("previ.exe")
    };
    let read = |path: String| hkcu.open_subkey(path).and_then(|k| k.get_value::<String, _>("ProgId")).map(|p| is_previ(&p)).unwrap_or(false);
    read(format!("{base}\\UserChoiceLatest")) || read(format!("{base}\\UserChoiceLatest\\ProgId")) || read(format!("{base}\\UserChoice"))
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

/// Reads a saved setting (settings.txt in Previ's settings folder, one `key=value` per line).
pub fn setting(key: &str) -> Option<String> {
    let text = std::fs::read_to_string(config_dir()?.join("settings.txt")).ok()?;
    text.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().to_string()))
}

pub fn set_setting(key: &str, value: &str) {
    let Some(dir) = config_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("settings.txt");
    let mut lines: Vec<String> = std::fs::read_to_string(&path).unwrap_or_default().lines().filter(|l| l.split_once('=').map(|(k, _)| k.trim() != key).unwrap_or(true)).map(String::from).collect();
    lines.push(format!("{key}={value}"));
    let _ = std::fs::write(path, lines.join("\n") + "\n");
}
