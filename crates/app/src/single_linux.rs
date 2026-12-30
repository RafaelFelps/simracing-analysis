//! Um app só por pasta de dados: abrir de novo traz para a frente a janela que já existe.
//!
//! No Wayland, um programa não mexe na janela de outro. Quem chega depois deixa um arquivo, e o
//! app aberto, ao vê-lo, o apaga e se mostra.

use std::path::Path;
use std::time::{Duration, Instant};

use sra_core::turn::Turn;

const LOCK: &str = "janela.lock";
const CALL: &str = "janela.chamada";

/// A vez de ter a janela, a guardar enquanto o app estiver aberto. `None`: outro app já a tem
/// e foi chamado.
pub fn claim(dir: &Path, _title: &str, _focus: bool) -> Option<Turn> {
    let mut turn = Turn::new(dir, LOCK);
    if turn.mine() {
        called(dir);
        return Some(turn);
    }
    let call = dir.join(CALL);
    let _ = std::fs::write(&call, "");
    // O outro pode estar ainda abrindo ou já fechando. Se nada mudar, abre assim mesmo.
    let limit = Instant::now() + Duration::from_secs(5);
    while Instant::now() < limit {
        std::thread::sleep(Duration::from_millis(100));
        if turn.mine() {
            break;
        }
        if !call.exists() {
            return None;
        }
    }
    called(dir);
    Some(turn)
}

/// Verdadeiro uma vez a cada chamada de outro app.
pub fn called(dir: &Path) -> bool {
    std::fs::remove_file(dir.join(CALL)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_app_calls_the_first() {
        let dir = std::env::temp_dir().join(format!("sra-janela-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = claim(&dir, "", true);
        assert!(first.is_some() && !called(&dir));
        let other = std::thread::spawn({
            let dir = dir.clone();
            move || claim(&dir, "", true).is_none()
        });
        let limit = Instant::now() + Duration::from_secs(4);
        while !called(&dir) {
            assert!(Instant::now() < limit);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(other.join().unwrap());
        drop(first);
        assert!(claim(&dir, "", true).is_some());
        let _ = std::fs::remove_dir_all(dir);
    }
}
