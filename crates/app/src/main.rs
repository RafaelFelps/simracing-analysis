#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod car3d;
mod charts;
mod hotkey;
mod overlay;
mod theme;
mod views;

use eframe::egui;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    // `--capturas <pasta>`: carrega a demonstração, salva uma imagem de cada tela e sai.
    let shots = args
        .iter()
        .position(|a| a == "--capturas")
        .and_then(|i| args.get(i + 1))
        .cloned();
    if has("--overlay") {
        return overlay::run(has("--demo"), shots.map(Into::into));
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SimRacing Analysis")
            .with_icon(car3d::window_icon())
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([980.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "SimRacing Analysis",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::App::new(&cc.egui_ctx, shots.map(Into::into))?))
        }),
    )
}
