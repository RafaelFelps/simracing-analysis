//! Mostra o que cada jogo aberto está publicando: `cargo run -p sra-core --example diagnostico`

use sra_core::model::Sim;
use std::time::{Duration, Instant};

fn main() {
    let secs = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(5);
    for sim in Sim::GAMES {
        let Some(mut r) = sra_core::sims::open(sim) else {
            println!("{}: memória compartilhada não encontrada", sim.label());
            continue;
        };
        let start = Instant::now();
        let (mut n, mut last) = (0, None);
        while start.elapsed() < Duration::from_secs(secs) {
            if let Some(f) = r.poll() {
                n += 1;
                last = Some(f);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        println!("{}: {:.0} leituras/s", sim.label(), n as f32 / secs as f32);
        if let Some(f) = last {
            println!("{f:#?}");
        }
    }
}
