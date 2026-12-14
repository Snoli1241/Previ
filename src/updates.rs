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

/// Checks for a newer release as soon as Previ starts and downloads it, reporting progress.
/// The app then installs it straight away if nothing is open, or offers a restart (and it is
/// applied automatically on the next launch otherwise).
pub fn spawn_check(tx: Sender<UpdMsg>, wake: impl Fn() + Send + Sync + 'static) {
    let Some(url) = update_url() else { return };
    std::thread::spawn(move || {
        let Ok(um) = UpdateManager::new(HttpSource::new(url), None, None) else { return }; // not installed (dev build)
        let info = match um.check_for_updates() {
            Ok(UpdateCheck::UpdateAvailable(info)) => info,
            Ok(_) => {
                let _ = tx.send(UpdMsg::UpToDate);
                wake();
                return;
            }
            Err(_) => {
                let _ = tx.send(UpdMsg::Failed);
                wake();
                return;
            }
        };
        let v = info.TargetFullRelease.Version.clone();
        let _ = tx.send(UpdMsg::Found(v.clone()));
        wake();
        let (ptx, prx) = std::sync::mpsc::channel::<i16>();
        let tx2 = tx.clone();
        let wake = std::sync::Arc::new(wake);
        let w2 = wake.clone();
        let fwd = std::thread::spawn(move || {
            for p in prx {
                let _ = tx2.send(UpdMsg::Progress(p as f32 / 100.0));
                w2();
            }
        });
        let ok = um.download_updates(&info, Some(ptx)).is_ok();
        let _ = fwd.join();
        if ok {
            *READY.lock().unwrap() = Some((um, info));
            let _ = tx.send(UpdMsg::Ready(v));
        } else {
            let _ = tx.send(UpdMsg::Failed);
        }
        wake();
    });
}

/// Installs the downloaded update and restarts Previ with the same files open.
pub fn restart_into_update(files: Vec<std::path::PathBuf>) {
    if let Some((um, info)) = READY.lock().unwrap().take() {
        let args: Vec<String> = files.iter().map(|p| p.to_string_lossy().to_string()).collect();
        let _ = um.apply_updates_and_restart_with_args(&info, args);
    }
}

/// Checks again on request (from Settings).
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
