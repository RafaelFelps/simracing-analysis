//! Interface em Dioxus com os componentes da rust-ui. Com `--overlay`, o mesmo executável é o overlay.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod charts;
mod maps;
mod scene;
#[cfg_attr(target_os = "linux", path = "single_linux.rs")]
mod single;
mod state;
mod ui;
mod views;

use scene::SCRIPT;

use dioxus::desktop::{Config, LogicalPosition, LogicalSize, WindowBuilder, tao::window::Icon};

const CSS: &str = include_str!("../assets/app.css");
const TITLE: &str = "SimRacing Analysis";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    if has("--overlay") {
        // `--capturas <pasta>`: salva uma imagem do overlay e sai.
        let i = args.iter().position(|a| a == "--capturas");
        let shot = i.and_then(|i| args.get(i + 1)).map(Into::into);
        if sra_overlay::run(has("--demo"), shot).is_err() {
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "linux")]
    prepare_webkit();
    // Os testes rodam com a janela fora da tela, sem roubar o foco.
    let hidden = std::env::var_os("SRA_FORA_DA_TELA").is_some();
    let Some(_turn) = single::claim(&sra_core::data_dir(), TITLE, !hidden) else {
        return;
    };
    let mut window = WindowBuilder::new()
        .with_title(TITLE)
        .with_inner_size(LogicalSize::new(1440.0, 900.0))
        .with_min_inner_size(LogicalSize::new(1080.0, 680.0));
    let away = LogicalPosition::new(-20_000.0, -20_000.0);
    if hidden {
        window = window.with_position(away).with_focused(false);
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
    if hidden {
        // Na criação, uma posição fora de todos os monitores é ignorada. Aqui ela ainda não apareceu.
        config = config.with_on_window(move |window, _| window.set_outer_position(away));
    }
    dioxus::LaunchBuilder::desktop().with_cfg(config).launch(views::Root);
}

/// Com o driver da NVIDIA, o WebKitGTK pode abrir uma janela em branco ao usar DMA-BUF.
#[cfg(target_os = "linux")]
fn prepare_webkit() {
    const VAR: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
    if std::env::var_os(VAR).is_none() && std::path::Path::new("/proc/driver/nvidia/version").exists() {
        // SAFETY: chamada no começo do `main`, antes de qualquer outra thread.
        unsafe { std::env::set_var(VAR, "1") };
    }
}

fn icon() -> Option<Icon> {
    let png = include_bytes!("../assets/icone.png");
    let i = image::load_from_memory(png).ok()?.into_rgba8();
    let (w, h) = i.dimensions();
    Icon::from_rgba(i.into_raw(), w, h).ok()
}
