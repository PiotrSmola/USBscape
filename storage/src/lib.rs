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
const EVENTS: TableDefinition<u64, &str> = TableDefinition::new("events_v1");
const CABLES: TableDefinition<u64, &str> = TableDefinition::new("cables_v1");
/// Oldest connection events are dropped beyond this.
const KEEP: u64 = 4000;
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
    /// How clear the glass is, from 0 (solid) to 100.
    pub clarity: u8,
    /// The user has chosen the clarity at the first start.
    pub welcomed: bool,
    /// The tour was seen or skipped.
    pub toured: bool,
    /// The version whose changes the user knows.
    pub seen: String,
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
            clarity: 70,
            welcomed: false,
            toured: false,
            seen: String::new(),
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
    /// The key of the port that a person joined with this one to one socket.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pair: Option<String>,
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Change {
    #[default]
    Connected,
    Disconnected,
    /// The device stayed, but its link speed or status is different.
    Changed,
}
/// One line of the connection log.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub timestamp: u64,
    pub change: Change,
    pub device: String,
    pub name: String,
    pub port: String,
    pub speed: Speed,
    pub failed: bool,
}
/// How often a device vanished since a moment. Several times an hour is a loose
/// socket, a bad cable or too little power rather than a person unplugging it.
pub fn dropouts(events: &[Event], device: &str, since: u64) -> usize {
    events
        .iter()
        .filter(|e| e.change == Change::Disconnected && e.device == device && e.timestamp >= since)
        .count()
}
/// What one cable achieved with a given device.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Cable {
    pub timestamp: u64,
    pub label: String,
    pub device: String,
    pub name: String,
    pub port: String,
    pub speed: Speed,
    pub max_speed: Speed,
    pub read: Option<f64>,
    pub write: Option<f64>,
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
        txn.open_table(EVENTS)?;
        txn.open_table(CABLES)?;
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
        self.rows(HISTORY)
    }
    /// Append in order and trim the tail.
    pub fn record(&self, events: &[Event]) -> Result<()> {
        let tx = self.db.begin_write()?;
        {
            let mut table = tx.open_table(EVENTS)?;
            let mut next = table.last()?.map_or(0, |(k, _)| k.value() + 1);
            for e in events {
                table.insert(next, serde_json::to_string(e)?.as_str())?;
                next += 1;
            }
            if next > KEEP {
                table.retain_in(..next - KEEP, |_, _| false)?;
            }
        }
        tx.commit()?;
        Ok(())
    }
    /// Newest first.
    pub fn events(&self) -> Result<Vec<Event>> {
        self.rows(EVENTS)
    }
    pub fn add_cable(&self, c: &Cable) -> Result<()> {
        let tx = self.db.begin_write()?;
        tx.open_table(CABLES)?
            .insert(c.timestamp, serde_json::to_string(c)?.as_str())?;
        tx.commit()?;
        Ok(())
    }
    pub fn remove_cable(&self, timestamp: u64) -> Result<()> {
        let tx = self.db.begin_write()?;
        tx.open_table(CABLES)?.remove(timestamp)?;
        tx.commit()?;
        Ok(())
    }
    pub fn cables(&self) -> Result<Vec<Cable>> {
        self.rows(CABLES)
    }
    fn rows<T: serde::de::DeserializeOwned>(
        &self,
        table: TableDefinition<u64, &str>,
    ) -> Result<Vec<T>> {
        let tx = self.db.begin_read()?;
        let table = tx.open_table(table)?;
        let mut out = Vec::new();
        for row in table.iter()?.rev() {
            out.extend(serde_json::from_str(row?.1.value()));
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
    fn connection_log_is_bounded_and_counts_dropouts() {
        let d = tempfile::tempdir().unwrap();
        let db = Store::open(d.path().to_owned()).unwrap();
        let event = |timestamp, change| Event {
            timestamp,
            change,
            device: "disk".into(),
            ..Default::default()
        };
        // Same millisecond must not overwrite the earlier entry.
        db.record(&[event(5, Change::Disconnected), event(5, Change::Connected)])
            .unwrap();
        db.record(&[event(9, Change::Disconnected)]).unwrap();
        let log = db.events().unwrap();
        assert_eq!(log.len(), 3);
        assert_eq!(log[0].timestamp, 9);
        assert_eq!(dropouts(&log, "disk", 0), 2);
        assert_eq!(dropouts(&log, "disk", 6), 1);
        assert_eq!(dropouts(&log, "mouse", 0), 0);
        let many: Vec<_> = (0..KEEP + 7).map(|t| event(t, Change::Changed)).collect();
        db.record(&many).unwrap();
        assert_eq!(db.events().unwrap().len(), KEEP as usize);
        let cable = |timestamp| Cable {
            timestamp,
            ..Default::default()
        };
        db.add_cable(&cable(1)).unwrap();
        db.add_cable(&cable(2)).unwrap();
        db.remove_cable(1).unwrap();
        assert_eq!(db.cables().unwrap()[0].timestamp, 2);
    }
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
                pair: Some("other".into()),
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
        let label = db.labels().unwrap().remove("key").unwrap();
        assert_eq!(
            (&*label.name, label.pair.as_deref()),
            ("przód", Some("other"))
        );
    }
}
