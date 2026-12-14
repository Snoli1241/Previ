#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use previ::{app::App, updates};
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    // Velopack install/update/uninstall hooks run here and exit before any window opens.
    #[allow(unused_mut)]
    let mut velo = velopack::VelopackApp::build();
    #[cfg(windows)]
    {
        velo = velo
            .on_after_install_fast_callback(|_| previ::shell::register())
            .on_after_update_fast_callback(|_| previ::shell::register())
            .on_before_uninstall_fast_callback(|_| previ::shell::unregister());
    }
    velo.run();

    std::thread::spawn(previ::shell::ensure_registered);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let new_window = args.iter().any(|a| a == "--new-window");
    let files: Vec<PathBuf> = args.iter().filter(|a| a.to_lowercase().ends_with(".pdf")).map(PathBuf::from).filter(|p| p.is_file()).collect();
    // opened from Explorer while Previ is already running: hand the files to that window
    if !new_window && !files.is_empty() && previ::instance::forward(&files) {
        return Ok(());
    }
    // a tab dragged out of another window opens where it was dropped
    let at: Option<[f32; 2]> = args.iter().position(|a| a == "--at").and_then(|i| args.get(i + 1)).and_then(|v| {
        let (x, y) = v.split_once(',')?;
        Some([x.parse().ok()?, y.parse().ok()?])
    });
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).ok();
    // the window comes back where you left it (saved by the app); the first time it's sized to
    // the screen on the first frame
    let saved: Option<Vec<f32>> = previ::shell::setting("window").map(|v| v.split(',').filter_map(|n| n.trim().parse().ok()).collect()).filter(|v: &Vec<f32>| v.len() == 5);
    let size = saved.as_ref().map(|v| [v[2].max(640.0), v[3].max(420.0)]).unwrap_or([1360.0, 900.0]);
    let mut vp = egui::ViewportBuilder::default().with_title("Previ").with_inner_size(size).with_min_inner_size([640.0, 420.0]).with_drag_and_drop(true);
    if let Some(v) = &saved {
        if at.is_none() {
            vp = vp.with_position([v[0], v[1]]);
            if v[4] > 0.5 {
                vp = vp.with_maximized(true);
            }
        }
    }
    if let Some(i) = icon {
        vp = vp.with_icon(std::sync::Arc::new(i));
    }
    if let Some(p) = at {
        vp = vp.with_position(p);
    }
    let opts = eframe::NativeOptions { viewport: vp, centered: at.is_none() && saved.is_none(), ..Default::default() };
    eframe::run_native(
        "Previ",
        opts,
        Box::new(move |cc| {
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = cc.egui_ctx.clone();
            updates::spawn_check(tx, move || ctx.request_repaint());
            let (ftx, frx) = std::sync::mpsc::channel();
            let ctx2 = cc.egui_ctx.clone();
            previ::instance::listen(ftx, move || ctx2.request_repaint());
            Ok(Box::new(App::new(cc, files, Some(rx), Some(frx))))
        }),
    )
}
