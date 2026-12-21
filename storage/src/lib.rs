//! Local preferences, physical-port labels and versioned test history.
use disk_bench::Report;
use redb::{Database, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use usb_core::Speed;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
const HISTORY: TableDefinition<u64, &str> = TableDefinition::new("bench_v1");
const LABELS: TableDefinition<&str, &str> = TableDefinition::new("ports_v1");
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Quality {
    #[default]
    Auto,
    Glass,
    Matte,
    Flat,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Settings {
    pub polish: bool,
    pub theme: Theme,
    pub quality: Quality,
    pub expert: bool,
    pub notifications: bool,
    pub prompt: bool,
    pub autostart: bool,
    pub motion: bool,
    pub hotkey: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            polish: false,
            theme: Theme::System,
            quality: Quality::Auto,
            expert: false,
            notifications: true,
            prompt: false,
            autostart: false,
            motion: true,
            hotkey: "U".into(),
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Label {
    pub name: String,
    pub position: Option<[f32; 2]>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Record {
    pub timestamp: u64,
    pub name: String,
    pub device: String,
    pub port: String,
    pub speed: Speed,
    pub result: Report,
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub fn location() -> io::Result<PathBuf> {
    let exe = env::current_exe()?;
    if let Some(dir) = exe.parent()
        && dir.join("portable").is_file()
    {
        return Ok(dir.to_owned());
    }
    #[cfg(windows)]
    let home = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "linux")]
    let home = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|d| PathBuf::from(d).join(".local/share")));
    #[cfg(target_os = "macos")]
    let home = env::var_os("HOME").map(|d| PathBuf::from(d).join("Library/Application Support"));
    Ok(home.ok_or(io::ErrorKind::NotFound)?.join("USBscape"))
}
fn backup(path: &Path) -> io::Result<()> {
    let b = path.with_extension(format!("{}.bak", now()));
    if b.exists() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(path, b)
}
pub struct Store {
    db: Database,
    pub dir: PathBuf,
}
impl Store {
    pub fn open(dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&dir)?;
        let p = dir.join("usbscape.redb");
        let db = match Database::create(&p) {
            Ok(db) => db,
            Err(redb::DatabaseError::Storage(redb::StorageError::Corrupted(_))) => {
                backup(&p)?;
                Database::create(p)?
            }
            Err(e) => return Err(e.into()),
        };
        let txn = db.begin_write()?;
        txn.open_table(HISTORY)?;
        txn.open_table(LABELS)?;
        txn.commit()?;
        Ok(Self { db, dir })
    }
    pub fn settings(&self, polish: bool) -> Result<Settings> {
        let path = self.dir.join("settings.toml");
        match fs::read(&path) {
            Ok(bytes) => match String::from_utf8(bytes)
                .ok()
                .and_then(|s| toml::from_str(&s).ok())
            {
                Some(data) => return Ok(data),
                None => backup(&path)?,
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        Ok(Settings {
            polish,
            ..Default::default()
        })
    }
    pub fn save(&self, prefs: &Settings) -> Result<()> {
        use io::Write;
        let temp = self.dir.join(format!("settings-{}.tmp", now()));
        let mut f = fs::File::create_new(&temp)?;
        f.write_all(toml::to_string_pretty(prefs)?.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(temp, self.dir.join("settings.toml"))?;
        Ok(())
    }
    pub fn label(&self, key: &str, label: &Label) -> Result<()> {
        let tx = self.db.begin_write()?;
        tx.open_table(LABELS)?
            .insert(key, serde_json::to_string(label)?.as_str())?;
        tx.commit()?;
        Ok(())
    }
    pub fn labels(&self) -> Result<BTreeMap<String, Label>> {
        let tx = self.db.begin_read()?;
        let table = tx.open_table(LABELS)?;
        let mut out = BTreeMap::new();
        for row in table.iter()? {
            let (k, v) = row?;
            if let Ok(l) = serde_json::from_str(v.value()) {
                out.insert(k.value().into(), l);
            }
        }
        Ok(out)
    }
    pub fn add(&self, r: &Record) -> Result<()> {
        let tx = self.db.begin_write()?;
        tx.open_table(HISTORY)?
            .insert(r.timestamp, serde_json::to_string(r)?.as_str())?;
        tx.commit()?;
        Ok(())
    }
    pub fn history(&self) -> Result<Vec<Record>> {
        let tx = self.db.begin_read()?;
        let table = tx.open_table(HISTORY)?;
        let mut out = Vec::new();
        for row in table.iter()?.rev() {
            if let Ok(r) = serde_json::from_str(row?.1.value()) {
                out.push(r);
            }
        }
        Ok(out)
    }
    pub fn log(&self, reason: &str) {
        use io::Write;
        let p = self.dir.join("usbscape.log");
        if fs::metadata(&p).is_ok_and(|m| m.len() > 512 * 1024) {
            let _ = fs::rename(&p, p.with_extension("old.log"));
        }
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(p) {
            let _ = writeln!(f, "{} {reason}", now());
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reopen_and_recover() {
        let d = tempfile::tempdir().unwrap();
        let db = Store::open(d.path().to_owned()).unwrap();
        fs::write(d.path().join("settings.toml"), "=[broken").unwrap();
        let s = db.settings(true).unwrap();
        assert!(s.polish);
        assert!(
            fs::read_dir(d.path())
                .unwrap()
                .any(|e| e.unwrap().path().extension().unwrap() == "bak")
        );
        db.save(&s).unwrap();
        db.label(
            "key",
            &Label {
                name: "przód".into(),
                position: Some([0.3, 0.2]),
            },
        )
        .unwrap();
        for timestamp in [3, 1, 2] {
            db.add(&Record {
                timestamp,
                ..Default::default()
            })
            .unwrap()
        }
        drop(db);
        let db = Store::open(d.path().to_owned()).unwrap();
        assert_eq!(db.settings(false).unwrap(), s);
        assert_eq!(
            db.history()
                .unwrap()
                .iter()
                .map(|r| r.timestamp)
                .collect::<Vec<_>>(),
            [3, 2, 1]
        );
        assert_eq!(db.labels().unwrap()["key"].name, "przód");
    }
}
