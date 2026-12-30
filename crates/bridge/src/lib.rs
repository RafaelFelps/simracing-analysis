//! O espelho que leva a telemetria do Proton para o Linux.
//!
//! Um jogo no Proton publica a memória compartilhada dentro do Wine, onde um programa do
//! Linux não alcança. A ponte (`main.rs`) roda ao lado do jogo e copia cada bloco para um
//! arquivo em `/dev/shm`, que o app lê. Este módulo define o formato desse arquivo.

use std::time::{SystemTime, UNIX_EPOCH};

/// Todo bloco que algum leitor abre.
pub const BLOCKS: [&str; 8] = [
    "LMU_Data",
    "$pcars2$",
    "Local\\acpmf_static",
    "Local\\acpmf_physics",
    "Local\\acpmf_graphics",
    "Local\\acevo_pmf_static",
    "Local\\acevo_pmf_physics",
    "Local\\acevo_pmf_graphics",
];

const MAGIC: u32 = u32::from_le_bytes(*b"SRA1");
/// Marca, contador, tamanho dos dados e hora do último sinal de vida.
pub const HEADER: usize = 24;
pub const SEQ: usize = 4;
pub const BEAT: usize = 16;
/// Sem sinal de vida por este tempo, a ponte fechou.
const ALIVE_MS: u64 = 2000;

/// O nome do arquivo de um bloco.
pub fn file_name(block: &str) -> &str {
    block.strip_prefix("Local\\").unwrap_or(block)
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// O cabeçalho de um arquivo novo, ainda sem dados: o contador ímpar indica escrita em andamento.
pub fn header(len: usize) -> [u8; HEADER] {
    let mut h = [0; HEADER];
    h[..4].copy_from_slice(&MAGIC.to_le_bytes());
    h[SEQ..8].copy_from_slice(&1u32.to_le_bytes());
    h[8..16].copy_from_slice(&(len as u64).to_le_bytes());
    h[BEAT..].copy_from_slice(&now_ms().to_le_bytes());
    h
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Header {
    pub seq: u32,
    pub len: usize,
    beat: u64,
}

impl Header {
    pub fn parse(h: &[u8; HEADER]) -> Option<Header> {
        let long = |i: usize| u64::from_le_bytes(h[i..i + 8].try_into().unwrap());
        let int = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap());
        (int(0) == MAGIC).then(|| Header {
            seq: int(SEQ),
            len: long(8) as usize,
            beat: long(BEAT),
        })
    }

    pub fn alive(&self) -> bool {
        now_ms().abs_diff(self.beat) < ALIVE_MS
    }

    pub fn writing(&self) -> bool {
        self.seq % 2 == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_file_is_alive_but_has_no_data_yet() {
        let mut raw = header(5000);
        let h = Header::parse(&raw).unwrap();
        assert!(h.alive() && h.writing());
        assert_eq!(h.len, 5000);
        raw[BEAT..].copy_from_slice(&(now_ms() - 5000).to_le_bytes());
        assert!(!Header::parse(&raw).unwrap().alive());
        raw[0] = 0;
        assert_eq!(Header::parse(&raw), None);
    }

    #[test]
    fn files_drop_the_windows_namespace() {
        assert_eq!(file_name("Local\\acpmf_physics"), "acpmf_physics");
        assert_eq!(file_name("$pcars2$"), "$pcars2$");
    }
}
