//! The app's own data: project list, runs (agents, builds, shells), presets and settings.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Result, bail};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::{cmd, hashes::Map};

pub struct Db(Mutex<Connection>);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Run {
    pub id: String,
    pub project: String,
    /// `agent`, `build`, `deploy` or `shell`
    pub kind: String,
    pub title: String,
    /// Agent id or recipe name.
    pub what: String,
    /// Extra arguments as typed.
    pub args: String,
    pub prompt: String,
    /// The agent's own session id.
    pub session: String,
    pub started: i64,
    pub ended: Option<i64>,
    pub exit_code: Option<i32>,
    pub commit: String,
    /// Roadmap items the run works on.
    pub items: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preset {
    #[serde(default)]
    pub id: i64,
    pub name: String,
    pub agent: String,
    pub args: String,
    pub prompt: String,
}

/// One coverage measurement.
#[derive(Debug, Clone, Serialize)]
pub struct Point {
    pub time: i64,
    pub commit: String,
    pub covered: usize,
    pub total: usize,
}

pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("VIBEDECK_DATA_DIR") {
        return d.into();
    }
    if cfg!(target_os = "macos") {
        cmd::home().join("Library/Application Support/vibedeck")
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(cmd::home).join("vibedeck")
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| cmd::home().join(".local/share"))
            .join("vibedeck")
    }
}

const COLUMNS: &str =
    "id, project, kind, title, what, args, prompt, session, started, ended, exit_code, commit_hash, items";

fn run_row(r: &Row) -> rusqlite::Result<Run> {
    Ok(Run {
        id: r.get(0)?,
        project: r.get(1)?,
        kind: r.get(2)?,
        title: r.get(3)?,
        what: r.get(4)?,
        args: r.get(5)?,
        prompt: r.get(6)?,
        session: r.get(7)?,
        started: r.get(8)?,
        ended: r.get(9)?,
        exit_code: r.get(10)?,
        commit: r.get(11)?,
        items: r.get::<_, String>(12)?.split_whitespace().map(Into::into).collect(),
    })
}

impl Db {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        // Prompts and logs are private.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
        let c = Connection::open(dir.join("vibedeck.db"))?;
        c.busy_timeout(std::time::Duration::from_secs(5))?;
        c.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS projects (path TEXT PRIMARY KEY, added INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS runs (
                 id TEXT PRIMARY KEY, project TEXT NOT NULL, kind TEXT NOT NULL, title TEXT NOT NULL,
                 what TEXT NOT NULL, args TEXT NOT NULL, prompt TEXT NOT NULL, session TEXT NOT NULL,
                 started INTEGER NOT NULL, ended INTEGER, exit_code INTEGER, commit_hash TEXT NOT NULL);
             CREATE INDEX IF NOT EXISTS runs_project ON runs (project, kind, started);
             CREATE TABLE IF NOT EXISTS presets (
                 id INTEGER PRIMARY KEY, name TEXT NOT NULL, agent TEXT NOT NULL,
                 args TEXT NOT NULL, prompt TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS coverage (
                 project TEXT NOT NULL, time INTEGER NOT NULL, commit_hash TEXT NOT NULL,
                 covered INTEGER NOT NULL, total INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )?;
        // Added later. Another process may do the same at this moment.
        let has_items = "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'items'";
        let missing = || c.query_row(has_items, [], |r| r.get::<_, i64>(0)).map(|n| n == 0);
        if missing()?
            && let Err(e) = c.execute("ALTER TABLE runs ADD COLUMN items TEXT NOT NULL DEFAULT ''", [])
            && missing()?
        {
            return Err(e.into());
        }
        Ok(Self(Mutex::new(c)))
    }

    fn c(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn projects(&self) -> Result<Vec<String>> {
        let c = self.c();
        let mut s = c.prepare("SELECT path FROM projects ORDER BY path COLLATE NOCASE")?;
        Ok(s.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?)
    }

    pub fn add_project(&self, path: &Path) -> Result<String> {
        let p = path.canonicalize()?;
        if !p.is_dir() {
            bail!("not a folder: {}", p.display());
        }
        let p = p.to_string_lossy().into_owned();
        self.c().execute("INSERT OR IGNORE INTO projects VALUES (?1, ?2)", params![p, cmd::now()])?;
        Ok(p)
    }

    /// Take a project off the list. Its files are not touched. Its runs and measurements are only hidden, so that
    /// they are back when the project is added again.
    pub fn remove_project(&self, path: &str) -> Result<()> {
        self.c().execute("DELETE FROM projects WHERE path = ?1", [path])?;
        Ok(())
    }

    pub fn has_project(&self, path: &str) -> bool {
        self.c().query_row("SELECT 1 FROM projects WHERE path = ?1", [path], |_| Ok(())).is_ok()
    }

    pub fn add_run(&self, r: &Run) -> Result<()> {
        self.c().execute(
            &format!("INSERT INTO runs ({COLUMNS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)"),
            params![
                r.id,
                r.project,
                r.kind,
                r.title,
                r.what,
                r.args,
                r.prompt,
                r.session,
                r.started,
                r.ended,
                r.exit_code,
                r.commit,
                r.items.join(" ")
            ],
        )?;
        Ok(())
    }

    /// Note that a run works on a roadmap item as well.
    pub fn add_run_item(&self, id: &str, item: &str) -> Result<()> {
        // One statement, because several processes write here.
        self.c().execute(
            "UPDATE runs SET items = TRIM(items || ' ' || ?2)
             WHERE id = ?1 AND INSTR(' ' || items || ' ', ' ' || ?2 || ' ') = 0",
            [id, item],
        )?;
        Ok(())
    }

    pub fn end_run(&self, id: &str, code: Option<i32>) -> Result<()> {
        self.c().execute("UPDATE runs SET ended = ?2, exit_code = ?3 WHERE id = ?1", params![id, cmd::now(), code])?;
        Ok(())
    }

    /// A session is continued.
    pub fn reopen_run(&self, id: &str) -> Result<()> {
        self.c().execute("UPDATE runs SET ended = NULL, exit_code = NULL WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Runs left open by a crash have ended, with an unknown result.
    pub fn close_stale_runs(&self) -> Result<()> {
        self.c().execute("UPDATE runs SET ended = started WHERE ended IS NULL", [])?;
        Ok(())
    }

    pub fn run(&self, id: &str) -> Result<Option<Run>> {
        Ok(self.c().query_row(&format!("SELECT {COLUMNS} FROM runs WHERE id = ?1"), [id], run_row).optional()?)
    }

    /// Newest first. An empty project means all on the list, an empty kind all kinds.
    pub fn runs(&self, project: &str, kind: &str, limit: usize) -> Result<Vec<Run>> {
        let c = self.c();
        let mut s = c.prepare(&format!(
            "SELECT {COLUMNS} FROM runs WHERE (project = ?1 OR ?1 = '' AND project IN (SELECT path FROM projects))
             AND (?2 = '' OR kind = ?2)
             ORDER BY started DESC, rowid DESC LIMIT ?3"
        ))?;
        Ok(s.query_map(params![project, kind, limit as i64], run_row)?.collect::<Result<_, _>>()?)
    }

    pub fn rename_run(&self, id: &str, title: &str) -> Result<()> {
        self.c().execute("UPDATE runs SET title = ?2 WHERE id = ?1", [id, title])?;
        Ok(())
    }

    pub fn delete_run(&self, id: &str) -> Result<()> {
        self.c().execute("DELETE FROM runs WHERE id = ?1 AND ended IS NOT NULL", [id])?;
        Ok(())
    }

    pub fn presets(&self) -> Result<Vec<Preset>> {
        let c = self.c();
        let mut s = c.prepare("SELECT id, name, agent, args, prompt FROM presets ORDER BY name COLLATE NOCASE")?;
        Ok(s.query_map([], |r| {
            Ok(Preset { id: r.get(0)?, name: r.get(1)?, agent: r.get(2)?, args: r.get(3)?, prompt: r.get(4)? })
        })?
        .collect::<Result<_, _>>()?)
    }

    pub fn save_preset(&self, p: &Preset) -> Result<()> {
        if p.name.trim().is_empty() {
            bail!("the preset needs a name");
        }
        self.c().execute(
            "INSERT INTO presets VALUES (NULLIF(?1, 0), ?2, ?3, ?4, ?5)
             ON CONFLICT (id) DO UPDATE SET name = ?2, agent = ?3, args = ?4, prompt = ?5",
            params![p.id, p.name.trim(), p.agent, p.args, p.prompt],
        )?;
        Ok(())
    }

    pub fn delete_preset(&self, id: i64) -> Result<()> {
        self.c().execute("DELETE FROM presets WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn add_coverage(&self, project: &str, p: &Point) -> Result<()> {
        self.c().execute(
            "INSERT INTO coverage VALUES (?1, ?2, ?3, ?4, ?5)",
            params![project, p.time, p.commit, p.covered as i64, p.total as i64],
        )?;
        Ok(())
    }

    /// The latest measurements, oldest first.
    pub fn coverage(&self, project: &str, limit: usize) -> Result<Vec<Point>> {
        let c = self.c();
        let mut s = c.prepare(
            "SELECT time, commit_hash, covered, total FROM coverage WHERE project = ?1
             ORDER BY time DESC, rowid DESC LIMIT ?2",
        )?;
        let mut v: Vec<Point> = s
            .query_map(params![project, limit as i64], |r| {
                Ok(Point {
                    time: r.get(0)?,
                    commit: r.get(1)?,
                    covered: r.get::<_, i64>(2)? as usize,
                    total: r.get::<_, i64>(3)? as usize,
                })
            })?
            .collect::<Result<_, _>>()?;
        v.reverse();
        Ok(v)
    }

    /// The last run of one kind and name.
    pub fn last_run(&self, project: &str, kind: &str, what: &str) -> Result<Option<Run>> {
        Ok(self
            .c()
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM runs WHERE project = ?1 AND kind = ?2 AND what = ?3
                     ORDER BY started DESC, rowid DESC LIMIT 1"
                ),
                [project, kind, what],
                run_row,
            )
            .optional()?)
    }

    /// Update rewritten commits of a project: pairs of full old and new hashes.
    pub fn remap(&self, project: &str, pairs: &[(String, String)]) -> Result<()> {
        let map = Map::new(pairs.iter().map(|(old, new)| (old.clone(), Some(new.clone()))));
        let mut c = self.c();
        let t = c.transaction()?;
        for table in ["runs", "coverage"] {
            let hashes: Vec<String> = t
                .prepare(&format!("SELECT DISTINCT commit_hash FROM {table} WHERE project = ?1"))?
                .query_map([project], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            // All at once, because a new hash could start like an old one.
            let mut rows = vec![];
            for h in hashes {
                // The word tells that a hash of digits is one.
                let Some(new) = map.replace(format!("commit {h}").as_bytes()).0 else { continue };
                let new = String::from_utf8_lossy(&new["commit ".len()..]).into_owned();
                let mut s = t.prepare(&format!("SELECT rowid FROM {table} WHERE project = ?1 AND commit_hash = ?2"))?;
                let ids = s.query_map([project, &h], |r| r.get::<_, i64>(0))?.collect::<Result<Vec<_>, _>>()?;
                rows.extend(ids.into_iter().map(|id| (id, new.clone())));
            }
            for (id, new) in rows {
                t.execute(&format!("UPDATE {table} SET commit_hash = ?2 WHERE rowid = ?1"), params![id, new])?;
            }
        }
        Ok(t.commit()?)
    }

    pub fn setting(&self, key: &str) -> Option<String> {
        self.c().query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).ok()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.c().execute("INSERT OR REPLACE INTO settings VALUES (?1, ?2)", [key, value])?;
        Ok(())
    }

    pub fn custom_agents(&self) -> Vec<crate::agents::Agent> {
        self.setting("agents").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
}
