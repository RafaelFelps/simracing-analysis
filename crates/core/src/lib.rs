//! Núcleo do SimRacing Analysis: leitura dos simuladores, gravação de voltas,
//! análise e setups. Não depende da interface.

pub mod analysis;
pub mod coaching;
pub mod demo;
pub mod guides;
pub mod hotkey;
pub mod lapfile;
pub mod live;
pub mod model;
pub mod overlay;
pub mod recorder;
pub mod service;
pub mod settings;
pub mod setups;
pub mod sims;
pub mod stint;
pub mod storage;
pub mod turn;

use std::path::PathBuf;

/// Pasta de dados do app. `SRA_DATA_DIR` permite isolar testes.
pub fn data_dir() -> PathBuf {
    let dir = std::env::var_os("SRA_DATA_DIR").map(PathBuf::from).unwrap_or_else(|| {
        // No Windows, `%APPDATA%`; no Linux, `~/.local/share`.
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("SimRacingAnalysis")
    });
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
