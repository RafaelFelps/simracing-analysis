//! Formato `.srlap`: cabeçalho de 5 bytes + LZ4(postcard(Lap)).
//! É o mesmo conteúdo guardado no banco e o arquivo trocado entre pilotos.

use crate::model::Lap;
use anyhow::{Result, bail, ensure};

const MAGIC: &[u8; 4] = b"SRLP";
const VERSION: u8 = 1;
/// Teto ao descomprimir: um arquivo de terceiros não pode esgotar a memória.
const MAX_RAW: usize = 64 << 20;

pub fn encode(lap: &Lap) -> Result<Vec<u8>> {
    let raw = postcard::to_stdvec(lap)?;
    let mut out = MAGIC.to_vec();
    out.push(VERSION);
    out.extend((raw.len() as u32).to_le_bytes());
    out.extend(lz4_flex::block::compress(&raw));
    Ok(out)
}

pub fn decode(bytes: &[u8]) -> Result<Lap> {
    ensure!(bytes.len() > 9 && &bytes[..4] == MAGIC, "não é um arquivo .srlap");
    if bytes[4] != VERSION {
        bail!("versão {} do .srlap não suportada", bytes[4]);
    }
    let size = u32::from_le_bytes(bytes[5..9].try_into()?) as usize;
    ensure!(size <= MAX_RAW, "arquivo de volta grande demais");
    let raw = lz4_flex::block::decompress(&bytes[9..], size)?;
    let lap: Lap = postcard::from_bytes(&raw)?;
    let m = &lap.meta;
    ensure!(
        lap.samples.len() >= 10
            && m.track_length.is_finite()
            && (100.0..100_000.0).contains(&m.track_length)
            && m.time.is_finite()
            && m.time > 0.0
            && lap.samples.iter().all(|s| {
                [
                    s.dist, s.t, s.speed, s.throttle, s.brake, s.steer, s.rpm, s.lat_g, s.long_g,
                ]
                .iter()
                .chain(&s.pos)
                .all(|v| v.is_finite())
            })
            && lap
                .samples
                .windows(2)
                .all(|w| w[1].dist > w[0].dist && w[1].t >= w[0].t),
        "volta corrompida"
    );
    Ok(lap)
}
