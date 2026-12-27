//! Interface em teste: Dioxus com os componentes da rust-ui, sobre o mesmo núcleo do app atual.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod charts;
mod maps;
mod scene;
mod state;
mod ui;
mod views;

use scene::SCRIPT;

use dioxus::desktop::{Config, LogicalPosition, LogicalSize, WindowBuilder, tao::window::Icon};

const CSS: &str = include_str!("../assets/app.css");
const TITLE: &str = "SimRacing Analysis · nova interface";

fn main() {
    let mut window = WindowBuilder::new()
        .with_title(TITLE)
        .with_inner_size(LogicalSize::new(1440.0, 900.0))
        .with_min_inner_size(LogicalSize::new(1080.0, 680.0));
    // Os testes rodam com a janela fora da tela, sem roubar o foco.
    if std::env::var_os("SRA_FORA_DA_TELA").is_some() {
        window = window
            .with_position(LogicalPosition::new(-20_000.0, -20_000.0))
            .with_focused(false);
    }
    let html = format!(
        r#"<!DOCTYPE html><html lang="pt-BR"><head><meta charset="utf-8"><title>{TITLE}</title><style>{CSS}</style></head><body><div id="main"></div><script>{SCRIPT}</script></body></html>"#
    );
    let mut config = Config::new()
        .with_window(window)
        .with_menu(None)
        .with_disable_context_menu(true)
        .with_background_color((14, 15, 18, 255))
        .with_data_directory(sra_core::data_dir().join("webview"))
        .with_custom_index(html);
    if let Some(icon) = icon() {
        config = config.with_icon(icon);
    }
    dioxus::LaunchBuilder::desktop().with_cfg(config).launch(views::Root);
}

fn icon() -> Option<Icon> {
    let png = include_bytes!("../../app/assets/icone.png");
    let i = image::load_from_memory(png).ok()?.into_rgba8();
    let (w, h) = i.dimensions();
    Icon::from_rgba(i.into_raw(), w, h).ok()
}
