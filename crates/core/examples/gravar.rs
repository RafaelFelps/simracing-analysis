//! Grava sem interface e mostra cada volta: `cargo run -p sra-core --example gravar -- <voltas> <minutos>`

use sra_core::model::fmt_time;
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
    while done < laps && start.elapsed() < Duration::from_secs(minutes * 60) {
        let live = shared.snapshot();
        let now = live.frame.map_or("sem jogo".to_string(), |f| {
            format!(
                "{} | {} | {} | {:.0} m | na pista: {}",
                f.track, f.layout, f.session, f.track_length, f.live
            )
        });
        if now != state {
            println!("[{:>4}s] {now}", start.elapsed().as_secs());
            state = now;
        }
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(Event::Lap(m)) => {
                // Volta de saída ou com passagem nos boxes é mostrada, mas não conta.
                done += usize::from(!m.pit);
                println!(
                    "VOLTA {} {} válida={} boxes={} terços={:?}",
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
