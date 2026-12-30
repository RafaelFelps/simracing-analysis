//! `bridge.exe <pasta> <jogo.exe> [argumentos]`: abre o jogo e, enquanto ele roda, copia a
//! telemetria dele para a pasta. Roda no Proton, no lugar do jogo; quem a chama é o
//! `simracing-analysis-game`. Só lê os blocos que o jogo publica, como o app faz no Windows.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod bridge;

#[cfg(windows)]
fn main() {
    std::process::exit(bridge::run());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("A ponte só roda no Wine: compile com --target x86_64-pc-windows-gnu");
    std::process::exit(1);
}
