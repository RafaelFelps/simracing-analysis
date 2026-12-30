//! Setup Manager: biblioteca local, detecção de jogo/carro/pista e instalação.

use crate::model::Sim;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_FILE: u64 = 4 << 20;
const MAX_ZIP_ENTRIES: usize = 2000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Setup {
    #[serde(default)]
    pub id: i64,
    pub sim: Sim,
    pub car: String,
    pub track: String,
    /// Nome do arquivo, como será instalado.
    pub name: String,
    /// Cópia na biblioteca do app.
    pub file: PathBuf,
    pub added_at: i64,
    pub installed: Option<PathBuf>,
}

impl Setup {
    /// O que falta para saber onde instalar.
    pub fn missing(&self) -> Option<&'static str> {
        match self.sim {
            Sim::Lmu if self.track.is_empty() => Some("pista"),
            Sim::Ac | Sim::AcEvo if self.car.is_empty() => Some("carro"),
            Sim::Ac | Sim::AcEvo if self.track.is_empty() => Some("pista"),
            _ => None,
        }
    }
}

/// Pasta de setups de cada jogo. O usuário pode trocar qualquer uma nas configurações.
pub type Roots = HashMap<Sim, PathBuf>;

pub fn detect_roots() -> Roots {
    let mut out = Roots::new();
    if let Some(p) = steam_game("Le Mans Ultimate") {
        out.insert(Sim::Lmu, p.join("UserData/player/Settings"));
    }
    if let Some(docs) = documents(Sim::Ac) {
        let ac = docs.join("Assetto Corsa");
        if ac.is_dir() || steam_game("assettocorsa").is_some() {
            out.insert(Sim::Ac, ac.join("setups"));
        }
    }
    if let Some(p) = documents(Sim::Ams2).and_then(|d| ams2_root(&d.join("Automobilista 2/savegame"))) {
        out.insert(Sim::Ams2, p);
    }
    if let Some(home) = home(Sim::AcEvo)
        && (home.join("Saved Games/ACE").is_dir() || steam_game("Assetto Corsa EVO").is_some())
    {
        out.insert(Sim::AcEvo, home.join("Saved Games/ACE/Car Setups"));
    }
    // Remontar pelos componentes uniformiza as barras do caminho.
    out.into_iter().map(|(s, p)| (s, p.components().collect())).collect()
}

/// `savegame/<id>/automobilista 2/vehiclesetups_*` (a mais nova) ou `tuningsetups`.
fn ams2_root(savegame: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = subdirs(savegame)
        .iter()
        .flat_map(|user| subdirs(&user.join("automobilista 2")))
        .filter(|p| {
            let n = file_name(p).to_lowercase();
            n.starts_with("vehiclesetups") || n == "tuningsetups"
        })
        .collect();
    found.sort_by_key(|p| file_name(p).to_lowercase());
    found
        .iter()
        .rfind(|p| file_name(p).to_lowercase().starts_with("vehicle"))
        .or(found.last())
        .cloned()
}

fn subdirs(p: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect()
}

fn file_name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// A pasta do usuário em que o jogo grava.
#[cfg(windows)]
fn home(_: Sim) -> Option<PathBuf> {
    dirs::home_dir()
}

#[cfg(windows)]
fn documents(_: Sim) -> Option<PathBuf> {
    dirs::document_dir()
}

/// No Proton, cada jogo tem um Windows só dele, em `steamapps/compatdata/<id do jogo>`.
#[cfg(not(windows))]
fn home(sim: Sim) -> Option<PathBuf> {
    let id = match sim {
        Sim::Lmu => "2399420",
        Sim::Ac => "244210",
        Sim::AcEvo => "3058630",
        Sim::Ams2 => "1066890",
        Sim::Demo => return None,
    };
    let user = Path::new("steamapps/compatdata")
        .join(id)
        .join("pfx/drive_c/users/steamuser");
    steam_libraries()
        .into_iter()
        .map(|l| l.join(&user))
        .find(|p| p.is_dir())
}

#[cfg(not(windows))]
fn documents(sim: Sim) -> Option<PathBuf> {
    let home = home(sim)?;
    ["Documents", "My Documents"]
        .map(|d| home.join(d))
        .into_iter()
        .find(|p| p.is_dir())
}

pub fn steam_game(folder: &str) -> Option<PathBuf> {
    steam_libraries()
        .into_iter()
        .map(|l| l.join("steamapps/common").join(folder))
        .find(|p| p.is_dir())
}

fn steam_libraries() -> Vec<PathBuf> {
    let Some(steam) = steam_path() else { return Vec::new() };
    let vdf = std::fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    let mut libs = vec![steam];
    libs.extend(vdf.lines().filter_map(|l| {
        let mut q = l.trim().split('"');
        (q.nth(1) == Some("path")).then(|| q.nth(1).map(|p| PathBuf::from(p.replace("\\\\", "\\"))))?
    }));
    libs
}

#[cfg(windows)]
fn steam_path() -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::*;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, val) = (wide("Software\\Valve\\Steam"), wide("SteamPath"));
    let mut buf = [0u16; 1024];
    let mut size = size_of_val(&buf) as u32;
    // SAFETY: strings terminadas em NUL; `size` é a capacidade de `buf` em bytes.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut _,
            &mut size,
        )
    };
    (rc == 0).then(|| {
        let s: Vec<u16> = buf.iter().copied().take_while(|c| *c != 0).collect();
        PathBuf::from(String::from_utf16_lossy(&s))
    })
}

#[cfg(not(windows))]
fn steam_path() -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    [
        ".local/share/Steam",
        ".steam/steam",
        ".steam/root",
        ".steam/debian-installation",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
    ]
    .map(|p| home.join(p))
    .into_iter()
    .find(|p| p.join("steamapps").is_dir())
}

/// Pistas já conhecidas pelo jogo, usadas para casar nomes de arquivo.
pub fn known_tracks(sim: Sim, roots: &Roots) -> Vec<String> {
    let mut v: Vec<String> = match sim {
        Sim::Lmu => roots.get(&sim).map(|r| subdirs(r)).unwrap_or_default(),
        Sim::Ac => steam_game("assettocorsa")
            .map(|p| subdirs(&p.join("content/tracks")))
            .unwrap_or_default(),
        Sim::AcEvo => roots
            .get(&sim)
            .map(|r| subdirs(r).iter().flat_map(|c| subdirs(c)).collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
    .iter()
    .map(|p| file_name(p))
    .filter(|n| n != "Showroom")
    .collect();
    v.sort();
    v.dedup();
    v
}

pub(crate) fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Apelidos comuns em nomes de setup -> trecho do nome da pasta.
const ALIASES: &[(&str, &str)] = &[
    ("cota", "americas"),
    ("austin", "americas"),
    ("lemans", "lemans"),
    ("sarthe", "lemans"),
    ("lusail", "qatar"),
    ("losail", "qatar"),
    ("algarve", "portimao"),
    ("saopaulo", "interlagos"),
    ("sakhir", "bahrain"),
    ("catalunya", "barcelona"),
    ("lecastellet", "paulricard"),
    ("spafrancorchamps", "spa"),
];

pub fn guess_track(text: &str, known: &[String]) -> Option<String> {
    let hay = norm(text);
    // Palavras curtas ("spa") só contam isoladas, para não casar dentro de outra.
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(norm)
        .collect();
    let has = |n: &str| {
        if n.len() >= 5 {
            hay.contains(n)
        } else {
            words.iter().any(|w| w == n)
        }
    };
    let generic = [
        "circuit",
        "road",
        "course",
        "international",
        "short",
        "track",
        "speedway",
    ];
    known
        .iter()
        .filter_map(|k| {
            let full = norm(k);
            let mut score = if has(&full) { full.len() * 2 } else { 0 };
            for w in k.split(|c: char| !c.is_alphanumeric()).map(norm) {
                if w.len() >= 4 && !generic.contains(&w.as_str()) && has(&w) {
                    score = score.max(w.len());
                }
            }
            for (alias, target) in ALIASES {
                if full.contains(target) && has(alias) {
                    score = score.max(alias.len());
                }
            }
            // No empate vence o nome mais curto (traçado principal).
            (score > 0).then_some(((score, std::cmp::Reverse(full.len())), k))
        })
        .max_by_key(|x| x.0)
        .map(|x| x.1.clone())
}

struct Detected {
    sim: Sim,
    car: String,
    track: String,
}

/// `path` pode incluir as pastas de dentro do zip, que costumam ter carro e pista.
fn detect(path: &str, data: &[u8], hint: Option<Sim>, roots: &Roots) -> Option<Detected> {
    let ext = Path::new(path).extension()?.to_string_lossy().to_lowercase();
    let text = String::from_utf8_lossy(data);
    let ini = |section: &str, key: &str| -> Option<String> {
        let mut on = section.is_empty();
        for l in text.lines().map(str::trim) {
            if l.starts_with('[') {
                on = section.is_empty() || l.eq_ignore_ascii_case(section);
            } else if on
                && let Some((k, v)) = l.split_once('=')
                && k.trim().eq_ignore_ascii_case(key)
            {
                return Some(v.trim().trim_matches('"').to_string());
            }
        }
        None
    };
    let mut parts: Vec<&str> = path.split(['/', '\\']).collect();
    parts.pop();
    let (sim, car) = match ext.as_str() {
        _ if hint == Some(Sim::Ams2) => (Sim::Ams2, String::new()),
        "svm" => (Sim::Lmu, ini("", "VehicleClassSetting").unwrap_or_default()),
        "ini" => (Sim::Ac, ini("[CAR]", "MODEL")?),
        "carsetup" => {
            // Estrutura do jogo: <carro>/<pista>/<arquivo>.
            let car = parts
                .len()
                .checked_sub(2)
                .map(|i| parts[i].to_string())
                .unwrap_or_default();
            (Sim::AcEvo, car)
        }
        _ => return None,
    };
    if hint.is_some_and(|h| h != sim) {
        return None;
    }
    let known = known_tracks(sim, roots);
    let mut track = guess_track(path, &known).unwrap_or_default();
    if track.is_empty() && matches!(sim, Sim::Ac | Sim::AcEvo) && parts.len() >= 2 {
        track = parts.last().unwrap().to_string();
    }
    Some(Detected { sim, car, track })
}

/// Um componente de caminho seguro: nada de `..`, separadores ou nomes reservados.
fn safe(name: &str) -> Result<String> {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim().trim_end_matches('.').to_string();
    let stem = clean.split('.').next().unwrap_or("").to_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")));
    ensure!(!clean.is_empty() && !reserved, "nome inválido: {name:?}");
    Ok(clean)
}

/// Copia para a biblioteca todos os setups de um arquivo, pasta ou zip.
pub fn import(path: &Path, hint: Option<Sim>, roots: &Roots, library: &Path) -> Result<Vec<Setup>> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    collect(path, &file_name(path), 0, &mut files)?;
    let mut out = Vec::new();
    for (rel, data) in files {
        let Some(d) = detect(&rel, &data, hint, roots) else {
            continue;
        };
        let name = safe(rel.rsplit(['/', '\\']).next().unwrap_or(&rel))?;
        let part = |s: &str| if s.is_empty() { Ok("_".to_string()) } else { safe(s) };
        let dir = library.join(d.sim.code()).join(part(&d.car)?).join(part(&d.track)?);
        std::fs::create_dir_all(&dir)?;
        let file = free_name(&dir, &name, &data);
        std::fs::write(&file, &data)?;
        out.push(Setup {
            id: 0,
            sim: d.sim,
            car: d.car,
            track: d.track,
            name: file_name(&file),
            file,
            added_at: crate::now_unix(),
            installed: None,
        });
    }
    if out.is_empty() {
        bail!("nenhum setup reconhecido em {}", file_name(path));
    }
    Ok(out)
}

/// Mesmo nome com conteúdo diferente ganha um sufixo, sem sobrescrever.
fn free_name(dir: &Path, name: &str, data: &[u8]) -> PathBuf {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    (1..)
        .map(|i| match (i, ext) {
            (1, _) => dir.join(name),
            (_, "") => dir.join(format!("{stem} ({i})")),
            _ => dir.join(format!("{stem} ({i}).{ext}")),
        })
        .find(|p| !p.exists() || std::fs::read(p).is_ok_and(|b| b == data))
        .unwrap()
}

fn collect(path: &Path, rel: &str, depth: usize, out: &mut Vec<(String, Vec<u8>)>) -> Result<()> {
    if path.is_dir() {
        if depth < 6 {
            for e in std::fs::read_dir(path)?.flatten() {
                collect(&e.path(), &format!("{rel}/{}", file_name(&e.path())), depth + 1, out)?;
            }
        }
        return Ok(());
    }
    let is_zip = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if !is_zip {
        if std::fs::metadata(path)?.len() <= MAX_FILE {
            out.push((rel.to_string(), std::fs::read(path)?));
        }
        return Ok(());
    }
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path)?).context("zip inválido")?;
    ensure!(zip.len() <= MAX_ZIP_ENTRIES, "zip com arquivos demais");
    for i in 0..zip.len() {
        let e = zip.by_index(i)?;
        if e.is_dir() || e.size() > MAX_FILE {
            continue;
        }
        let name = e.name()?.into_owned();
        let mut data = Vec::new();
        // O tamanho declarado pode mentir; o limite vale para o que é lido.
        e.take(MAX_FILE).read_to_end(&mut data)?;
        out.push((format!("{rel}/{name}"), data));
    }
    Ok(())
}

pub fn target(s: &Setup, roots: &Roots) -> Result<PathBuf> {
    if let Some(m) = s.missing() {
        bail!("informe a {m} deste setup");
    }
    let root = roots.get(&s.sim).with_context(|| {
        format!(
            "pasta de setups do {} não encontrada; defina em Configurações",
            s.sim.label()
        )
    })?;
    let dir = match s.sim {
        Sim::Lmu => root.join(safe(&s.track)?),
        Sim::Ac | Sim::AcEvo => root.join(safe(&s.car)?).join(safe(&s.track)?),
        Sim::Ams2 | Sim::Demo => root.clone(),
    };
    Ok(dir.join(safe(&s.name)?))
}

/// Instala na pasta do jogo. Um arquivo diferente com o mesmo nome vira `.bak-<data>`.
pub fn install(s: &mut Setup, roots: &Roots) -> Result<PathBuf> {
    let to = target(s, roots)?;
    let data = std::fs::read(&s.file).with_context(|| format!("lendo {}", s.file.display()))?;
    std::fs::create_dir_all(to.parent().unwrap())?;
    if to.exists() && std::fs::read(&to)? != data {
        let mut n = crate::now_unix();
        let bak = loop {
            let p = to.with_file_name(format!("{}.bak-{n}", file_name(&to)));
            if !p.exists() {
                break p;
            }
            n += 1;
        };
        std::fs::rename(&to, bak)?;
    }
    std::fs::write(&to, data)?;
    s.installed = Some(to.clone());
    Ok(to)
}

/// Arquivos que parecem setup na pasta vigiada (sem entrar em subpastas).
pub fn scan(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut v = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        if !["svm", "ini", "carsetup", "zip"].contains(&ext.as_str()) {
            continue;
        }
        let Ok(m) = e.metadata() else { continue };
        let stamp = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        // Espera o download terminar de escrever.
        if m.is_file() && m.len() < 200 << 20 && stamp + 3 < crate::now_unix() as u64 {
            v.push((p, stamp));
        }
    }
    v
}
