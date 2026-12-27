//! Preferências do gerenciador de setups, comuns aos dois apps.

use crate::model::Sim;
use crate::setups::{self, Roots};
use crate::storage::Db;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Pastas de setups trocadas pelo usuário, pelo código do jogo.
    pub roots: HashMap<String, PathBuf>,
    pub watch_dir: Option<PathBuf>,
    pub auto_install: bool,
}

impl Settings {
    pub fn load(db: &Db) -> Self {
        db.get("settings").ok().flatten().unwrap_or_default()
    }

    pub fn save(&self, db: &Db) -> Result<()> {
        db.put("settings", self)
    }

    /// As pastas encontradas no PC, com as trocas do usuário por cima.
    pub fn all_roots(&self) -> Roots {
        let mut roots = setups::detect_roots();
        for (code, path) in &self.roots {
            if let Some(sim) = Sim::from_code(code) {
                roots.insert(sim, path.clone());
            }
        }
        roots
    }
}

/// Setups que apareceram na pasta vigiada desde a última consulta.
pub fn new_setups(db: &Db, watch: &std::path::Path, roots: &Roots) -> Result<Vec<PathBuf>> {
    let files = setups::scan(watch);
    let key = format!("vigia:{}", watch.display());
    let seen: Option<Vec<(PathBuf, u64)>> = db.get(&key)?;
    if seen.as_ref() == Some(&files) {
        return Ok(Vec::new());
    }
    db.put(&key, &files)?;
    // Na primeira vez, o que já estava na pasta fica de fora.
    let Some(seen) = seen else { return Ok(Vec::new()) };
    let trial = std::env::temp_dir().join("sra-teste-setup");
    // Zips e .ini de outras coisas são comuns nessa pasta: ignora sem alarde.
    let good = |p: &PathBuf| setups::import(p, None, roots, &trial).is_ok();
    let found = files.into_iter().filter(|f| !seen.contains(f)).map(|f| f.0);
    let found = found.filter(good).collect();
    let _ = std::fs::remove_dir_all(&trial);
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watched_folder_reports_only_new_setups() {
        let dir = std::env::temp_dir().join(format!("sra-vigia-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::memory().unwrap();
        // Os arquivos precisam de alguns segundos de vida, para não pegar um download no meio.
        let put = |name: &str, text: &str| {
            let f = std::fs::File::create(dir.join(name)).unwrap();
            std::io::Write::write_all(&mut &f, text.as_bytes()).unwrap();
            let past = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
            f.set_modified(past).unwrap();
        };
        let svm = "VehicleClassSetting=\"BMW_M4 GT3\"\n[GENERAL]\nNotes=\"\"\n";
        put("antigo.svm", svm);
        let look = || new_setups(&db, &dir, &Roots::new()).unwrap();
        assert!(look().is_empty());
        put("novo.svm", svm);
        put("nada.zip", "isto não é um zip");
        assert_eq!(look(), [dir.join("novo.svm")]);
        assert!(look().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
