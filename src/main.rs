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

    let files: Vec<PathBuf> = std::env::args().skip(1).filter(|a| a.to_lowercase().ends_with(".pdf")).map(PathBuf::from).filter(|p| p.is_file()).collect();
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).ok();
    let mut vp = egui::ViewportBuilder::default().with_title("Previ").with_inner_size([1200.0, 820.0]).with_min_inner_size([640.0, 420.0]).with_drag_and_drop(true);
    if let Some(i) = icon {
        vp = vp.with_icon(std::sync::Arc::new(i));
    }
    let opts = eframe::NativeOptions { viewport: vp, centered: true, ..Default::default() };
    eframe::run_native(
        "Previ",
        opts,
        Box::new(move |cc| {
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = cc.egui_ctx.clone();
            updates::spawn_check(tx, move || ctx.request_repaint());
            Ok(Box::new(App::new(cc, files, Some(rx))))
        }),
    )
}
