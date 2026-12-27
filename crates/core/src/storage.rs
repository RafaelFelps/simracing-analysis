use crate::coaching::Flow;
use crate::lapfile;
use crate::model::*;
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Serialize, de::DeserializeOwned};
use std::path::Path;

pub struct Db {
    con: Connection,
}

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        Self::init(Connection::open(path).with_context(|| format!("abrindo {}", path.display()))?)
    }

    pub fn open_default() -> Result<Db> {
        Self::open(&crate::data_dir().join("voltas.db"))
    }

    pub fn memory() -> Result<Db> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(con: Connection) -> Result<Db> {
        con.busy_timeout(std::time::Duration::from_secs(5))?;
        con.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             CREATE TABLE IF NOT EXISTS laps(
               id INTEGER PRIMARY KEY, kind TEXT NOT NULL, sim TEXT NOT NULL,
               track TEXT NOT NULL, layout TEXT NOT NULL, car TEXT NOT NULL,
               session_id INTEGER NOT NULL, time REAL NOT NULL, clean INTEGER NOT NULL,
               meta TEXT NOT NULL, data BLOB NOT NULL);
             CREATE INDEX IF NOT EXISTS laps_combo ON laps(sim, track, layout, car, time);
             CREATE INDEX IF NOT EXISTS laps_session ON laps(session_id);
             CREATE TABLE IF NOT EXISTS kv(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS setups(
               id INTEGER PRIMARY KEY, file TEXT NOT NULL UNIQUE, entry TEXT NOT NULL);",
        )?;
        Ok(Db { con })
    }

    /// Muda quando outra conexão, deste ou de outro processo, grava no banco.
    pub fn version(&self) -> i64 {
        self.con
            .query_row("PRAGMA data_version", [], |r| r.get(0))
            .unwrap_or_default()
    }

    pub fn save_lap(&self, lap: &mut Lap) -> Result<i64> {
        let m = &lap.meta;
        if m.kind == LapKind::Rival {
            // Só a melhor volta rival de cada categoria na sessão interessa.
            self.con.execute(
                "DELETE FROM laps WHERE kind=?1 AND session_id=?2 AND json_extract(meta, '$.class')=?3",
                params![kind(m.kind), m.session_id, m.class],
            )?;
        }
        self.con.execute(
            "INSERT INTO laps(kind,sim,track,layout,car,session_id,time,clean,meta,data)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                kind(m.kind),
                m.sim.code(),
                m.track,
                m.layout,
                m.car,
                m.session_id,
                m.time,
                m.clean(),
                serde_json::to_string(m)?,
                lapfile::encode(lap)?
            ],
        )?;
        lap.meta.id = self.con.last_insert_rowid();
        Ok(lap.meta.id)
    }

    pub fn lap(&self, id: i64) -> Result<Lap> {
        let q = "SELECT id, meta, data FROM laps WHERE id=?1";
        let (meta, data): (_, Vec<u8>) = self.con.query_row(q, [id], |r| Ok((meta_row(r)?, r.get(2)?)))?;
        let mut lap = lapfile::decode(&data)?;
        // O arquivo da volta traz uma cópia destes dados; vale o registro, que pode ter sido corrigido.
        lap.meta = meta.unwrap_or(LapMeta { id, ..lap.meta });
        Ok(lap)
    }

    /// Todas as voltas, da mais recente para a mais antiga, sem os traços.
    pub fn metas(&self) -> Result<Vec<LapMeta>> {
        let mut st = self
            .con
            .prepare("SELECT id, meta FROM laps ORDER BY session_id DESC, id")?;
        let rows = st.query_map([], meta_row)?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows.into_iter().flatten().collect())
    }

    pub fn delete_lap(&self, id: i64) -> Result<()> {
        self.con.execute("DELETE FROM laps WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn delete_sim(&self, sim: Sim) -> Result<()> {
        self.con.execute("DELETE FROM laps WHERE sim=?1", [sim.code()])?;
        Ok(())
    }

    fn ref_key(m: &LapMeta) -> String {
        serde_json::json!(["ref", m.sim.code(), m.track, m.layout, m.car]).to_string()
    }

    pub fn set_reference(&self, combo: &LapMeta, id: Option<i64>) -> Result<()> {
        self.put(&Self::ref_key(combo), &id)
    }

    /// Referência escolhida para carro e pista; sem escolha, a volta limpa mais rápida
    /// no mesmo carro.
    pub fn reference_for(&self, combo: &LapMeta) -> Result<Option<Lap>> {
        if let Some(Some(id)) = self.get::<Option<i64>>(&Self::ref_key(combo))?
            && let Ok(lap) = self.lap(id)
        {
            return Ok(Some(lap));
        }
        let id: Option<i64> = self
            .con
            .query_row(
                "SELECT id FROM laps WHERE sim=?1 AND track=?2 AND layout=?3 AND car=?4 AND clean=1
                 ORDER BY time LIMIT 1",
                params![combo.sim.code(), combo.track, combo.layout, combo.car],
                |r| r.get(0),
            )
            .optional()?;
        id.map(|id| self.lap(id)).transpose()
    }

    /// A melhor volta limpa do próprio piloto com o carro e a pista de `combo`.
    pub fn own_best(&self, combo: &LapMeta) -> Result<Option<LapMeta>> {
        let found = self
            .con
            .query_row(
                "SELECT id, meta FROM laps WHERE sim=?1 AND track=?2 AND layout=?3 AND car=?4
                 AND clean=1 AND kind='own' ORDER BY time LIMIT 1",
                params![combo.sim.code(), combo.track, combo.layout, combo.car],
                meta_row,
            )
            .optional()?;
        Ok(found.flatten())
    }

    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let v: Option<String> = self
            .con
            .query_row("SELECT value FROM kv WHERE key=?1", [key], |r| r.get(0))
            .optional()?;
        // Valor de uma versão antiga que não decodifica mais conta como ausente.
        Ok(v.and_then(|v| serde_json::from_str(&v).ok()))
    }

    pub fn put<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        self.con.execute(
            "INSERT INTO kv VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, serde_json::to_string(value)?],
        )?;
        Ok(())
    }

    pub fn flows(&self) -> Result<Vec<Flow>> {
        Ok(self.get("flows")?.unwrap_or_default())
    }

    pub fn save_flows(&self, f: &[Flow]) -> Result<()> {
        self.put("flows", &f)
    }

    pub fn setups(&self) -> Result<Vec<crate::setups::Setup>> {
        let mut st = self.con.prepare("SELECT id, entry FROM setups ORDER BY id DESC")?;
        let rows = st
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows
            .into_iter()
            .filter_map(|(id, e)| {
                let mut s: crate::setups::Setup = serde_json::from_str(&e).ok()?;
                s.id = id;
                Some(s)
            })
            .collect())
    }

    pub fn save_setup(&self, s: &mut crate::setups::Setup) -> Result<()> {
        let file = s.file.to_string_lossy();
        self.con.execute(
            "INSERT INTO setups(file, entry) VALUES(?1,?2)
             ON CONFLICT(file) DO UPDATE SET entry=excluded.entry",
            params![file, serde_json::to_string(s)?],
        )?;
        s.id = self
            .con
            .query_row("SELECT id FROM setups WHERE file=?1", [file], |r| r.get(0))?;
        Ok(())
    }

    pub fn delete_setup(&self, id: i64) -> Result<()> {
        self.con.execute("DELETE FROM setups WHERE id=?1", [id])?;
        Ok(())
    }
}

fn kind(k: LapKind) -> &'static str {
    match k {
        LapKind::Own => "own",
        LapKind::Rival => "rival",
        LapKind::Imported => "imported",
    }
}

fn meta_row(r: &Row) -> rusqlite::Result<Option<LapMeta>> {
    let id: i64 = r.get(0)?;
    let text: String = r.get(1)?;
    Ok(serde_json::from_str::<LapMeta>(&text).ok().map(|m| LapMeta { id, ..m }))
}

#[cfg(test)]
mod corrected {
    use super::*;

    #[test]
    fn the_record_wins_over_the_copy_inside_the_lap() {
        let db = Db::memory().unwrap();
        let mut lap = crate::demo::session().remove(0);
        lap.meta.valid = true;
        let id = db.save_lap(&mut lap).unwrap();
        let fix = "UPDATE laps SET meta=replace(meta, '\"valid\":true', '\"valid\":false')";
        assert_eq!(db.con.execute(fix, []).unwrap(), 1);
        let read = db.lap(id).unwrap();
        assert!(!read.meta.valid);
        assert_eq!((read.meta.id, &read.samples), (id, &lap.samples));
    }
}
