//! Grava sem interface e mostra cada volta: `cargo run -p sra-core --example gravar -- <voltas> <minutos>`

use sra_core::model::{LapKind, fmt_time};
use sra_core::service::{self, Event, Shared};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

fn main() {
    let arg = |i, d: u64| std::env::args().nth(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (laps, minutes) = (arg(1, 3) as usize, arg(2, 25));
    let shared = Arc::new(Shared::default());
    let (tx, rx) = mpsc::channel();
    service::spawn(shared.clone(), Some(tx));
    let start = Instant::now();
    let (mut done, mut state) = (0usize, String::new());
    // Com outros carros na pista, espera também a volta de um rival.
    let (mut others, mut rival) = (0usize, false);
    while (done < laps || others > 0 && !rival) && start.elapsed() < Duration::from_secs(minutes * 60) {
        let live = shared.snapshot();
        if let Some(f) = &live.frame {
            others = f.rivals.len();
        }
        let now = live.frame.map_or("sem jogo".to_string(), |f| {
            format!(
                "{} | {} | {} | {} | {:.0} m | na pista: {} | rivais: {}",
                f.track,
                f.car,
                f.class,
                f.session,
                f.track_length,
                f.live,
                f.rivals.len()
            )
        });
        if now != state {
            println!("[{:>4}s] {now}", start.elapsed().as_secs());
            state = now;
        }
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(Event::Lap(m)) => {
                // Volta de rival, de saída ou com passagem nos boxes é mostrada, mas não conta.
                rival |= m.kind == LapKind::Rival;
                done += usize::from(!m.pit && m.kind == LapKind::Own);
                println!(
                    "VOLTA {:?} {} | {} {} | {} {} válida={} boxes={} terços={:?}",
                    m.kind,
                    m.driver,
                    m.car,
                    m.class,
                    m.lap_number,
                    fmt_time(m.time),
                    m.valid,
                    m.pit,
                    m.thirds
                );
            }
            Ok(Event::Error(e)) => println!("ERRO {e}"),
            _ => {}
        }
    }
    println!("fim: {done} voltas");
}
