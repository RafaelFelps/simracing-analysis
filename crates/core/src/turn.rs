//! Com mais de um app aberto na mesma pasta de dados, decide quem faz cada coisa.

use std::fs::File;
use std::path::Path;

/// Um arquivo travado enquanto o dono estiver aberto. Quem não conseguiu assume se ele fechar.
pub struct Turn {
    lock: std::io::Result<File>,
    owner: bool,
}

impl Turn {
    pub fn new(dir: &Path, name: &str) -> Self {
        Turn {
            lock: File::create(dir.join(name)),
            owner: false,
        }
    }

    pub fn mine(&mut self) -> bool {
        // Sem conseguir criar o arquivo, melhor fazer em dobro que não fazer.
        self.owner = self.owner || self.lock.as_ref().map_or(true, |f| f.try_lock().is_ok());
        self.owner
    }

    /// Se outro processo está com a vez, sem tentar ficar com ela.
    pub fn taken(dir: &Path, name: &str) -> bool {
        File::create(dir.join(name)).is_ok_and(|f| f.try_lock().is_err())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_at_a_time() {
        let dir = std::env::temp_dir().join(format!("sra-turno-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut a, mut b) = (Turn::new(&dir, "x"), Turn::new(&dir, "x"));
        assert!(!Turn::taken(&dir, "x"));
        assert!(a.mine() && a.mine());
        assert!(!b.mine() && Turn::taken(&dir, "x"));
        drop(a);
        assert!(!Turn::taken(&dir, "x") && b.mine());
        drop(b);
        let _ = std::fs::remove_dir_all(dir);
    }
}
