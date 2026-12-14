//! Self-updating from GitHub Releases via Velopack. The release URL is baked in at build time
//! by the GitHub workflow (PREVI_UPDATE_URL); local builds never update themselves.
use crate::app::UpdMsg;
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use velopack::{sources::HttpSource, UpdateCheck, UpdateInfo, UpdateManager};

static READY: Mutex<Option<(UpdateManager, UpdateInfo)>> = Mutex::new(None);

pub fn update_url() -> Option<&'static str> {
    option_env!("PREVI_UPDATE_URL").filter(|s| !s.is_empty())
}

/// Checks for a newer release in the background and downloads it. Downloaded updates are applied
/// automatically the next time Previ starts, or right away if the user clicks "Restart now".
pub fn spawn_check(tx: Sender<UpdMsg>, wake: impl Fn() + Send + 'static) {
    let Some(url) = update_url() else { return };
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        let Ok(um) = UpdateManager::new(HttpSource::new(url), None, None) else { return }; // not installed (dev build)
        if let Ok(UpdateCheck::UpdateAvailable(info)) = um.check_for_updates() {
            if um.download_updates(&info, None).is_ok() {
                let v = info.TargetFullRelease.Version.clone();
                *READY.lock().unwrap() = Some((um, info));
                let _ = tx.send(UpdMsg::Ready(v));
                wake();
            }
        }
    });
}

pub fn restart_into_update() {
    if let Some((um, info)) = READY.lock().unwrap().take() {
        let _ = um.apply_updates_and_restart(&info);
    }
}
