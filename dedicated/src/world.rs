//! The game world behind the room: the same simulation the game runs, without a window.

use std::fs::File;
use std::path::{Path, PathBuf};

use busmanager_proto::{Command, PlayerId};
use busmanager_sim::host::{Applied, Host};
use busmanager_sim::osm::{self, MapData};
use busmanager_sim::session::{GameMode, Place};

use crate::config::Config;
use crate::room::Backend;

pub struct SimBackend {
    host: Host,
    save_path: Option<PathBuf>,
}

/// The name of the save file inside the data folder.
pub const SAVE_FILE: &str = "autosave.json";

impl Backend for SimBackend {
    fn apply(&mut self, player: PlayerId, command: &Command) -> Result<Option<String>, String> {
        match self.host.apply(player, command) {
            Applied::Done(text) => Ok(text),
            Applied::Refused(why) => Err(why),
        }
    }

    fn tick(&mut self, dt: f32) {
        self.host.tick(dt);
    }

    fn snapshot(&mut self) -> Option<Vec<u8>> {
        serde_json::to_vec(&self.host.save_data()?).ok()
    }

    fn save(&mut self) -> Result<Option<String>, String> {
        let Some(path) = self.save_path.clone() else {
            return Ok(None);
        };
        let data = self.host.save_data().ok_or("nothing to save")?;
        write_atomically(
            &path,
            &serde_json::to_vec(&data).map_err(|e| e.to_string())?,
        )?;
        Ok(Some(format!("game saved to {}", path.display())))
    }
}

/// Writes to a temporary file first and keeps the previous save as `.bak`, so a crash or a full disk
/// never leaves the only copy half-written.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    if path.exists() {
        let _ = std::fs::rename(path, path.with_extension("json.bak"));
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("cannot replace {}: {e}", path.display()))
}

impl SimBackend {
    pub fn new(map: MapData, mode: GameMode, city: &str, company: &str) -> SimBackend {
        let place = Place {
            osm_type: "relation".into(),
            osm_id: 0,
            display_name: city.to_string(),
        };
        SimBackend::with_place(map, mode, place, company)
    }

    pub fn with_place(map: MapData, mode: GameMode, place: Place, company: &str) -> SimBackend {
        SimBackend {
            host: Host::new(map, mode, place, company),
            save_path: None,
        }
    }

    /// Starts from a game that was saved (the host's own save).
    pub fn with_data(mut self, data: &busmanager_sim::savegame::SaveData) -> SimBackend {
        self.host.load(data);
        self
    }

    /// Saves go to `path`; if a save is already there the game continues from it.
    pub fn with_save(mut self, path: PathBuf) -> Result<SimBackend, String> {
        if path.exists() {
            let text =
                std::fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            let data: busmanager_sim::savegame::SaveData = serde_json::from_slice(&text)
                .map_err(|e| format!("{} is not a Bus Manager save: {e}", path.display()))?;
            self.host.load(&data);
            println!(
                "[server] continuing the game saved in {} (day {})",
                path.display(),
                data.day()
            );
        }
        self.save_path = Some(path);
        Ok(self)
    }

    pub fn host(&self) -> &Host {
        &self.host
    }
}

pub fn parse_mode(m: &str) -> GameMode {
    match m {
        "casual" => GameMode::Casual,
        "sandbox" => GameMode::Sandbox,
        _ => GameMode::Realistic,
    }
}

/// Reads a map file: `.pbf` (an OSM extract) or `.json` (an Overpass answer, as the game saves).
pub fn load_map(path: &Path) -> Result<MapData, String> {
    let name = path.to_string_lossy().to_ascii_lowercase();
    let map = if name.ends_with(".pbf") {
        osm::load_pbf(path)
    } else if name.ends_with(".json") {
        let f = File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
        osm::load_overpass(std::io::BufReader::new(f))
    } else {
        return Err(format!(
            "{}: a map must be a .osm.pbf or .json file",
            path.display()
        ));
    }
    .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if map.stops.is_empty() {
        return Err(format!("{} has no bus stops", path.display()));
    }
    Ok(map)
}

/// The city a map file stands for. The game's own cache files are named `city_<id>_v3.json` with a
/// `city_<id>.meta.json` next to them; for those the server knows which city to tell its players to
/// download. Any other file gets id 0, which players cannot download.
pub fn place_of(path: &Path, fallback_name: &str) -> Place {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let id = name
        .strip_prefix("city_")
        .and_then(|r| r.split('_').next())
        .and_then(|d| d.parse::<i64>().ok());
    if let Some(id) = id {
        let meta = path.with_file_name(format!("city_{id}.meta.json"));
        if let Some(p) = std::fs::read_to_string(meta)
            .ok()
            .and_then(|t| serde_json::from_str::<Place>(&t).ok())
        {
            return p;
        }
        return Place {
            osm_type: "relation".into(),
            osm_id: id,
            display_name: fallback_name.to_string(),
        };
    }
    Place {
        osm_type: "relation".into(),
        osm_id: 0,
        display_name: fallback_name.to_string(),
    }
}

/// The backend the settings ask for, or `None` (lobby only) when no map is configured.
pub fn backend_for(cfg: &Config) -> Result<Option<Box<dyn Backend>>, String> {
    let Some(path) = &cfg.map else {
        return Ok(None);
    };
    let path = Path::new(path);
    let map = load_map(path)?;
    let city = path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.trim_end_matches(".osm"))
        .unwrap_or("City")
        .to_string();
    let place = place_of(path, &city);
    if place.osm_id == 0 {
        println!(
            "[server] warning: {} is not a game cache file (city_<id>_v3.json), so players cannot download the same city; use the file from the game's cache folder",
            path.display()
        );
    }
    let backend = SimBackend::with_place(map, parse_mode(&cfg.mode), place, &cfg.company)
        .with_save(Path::new(&cfg.data).join(SAVE_FILE))?;
    Ok(Some(Box::new(backend)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_map_files_are_explained() {
        assert!(load_map(Path::new("/nonexistent/city.pbf")).is_err());
        assert!(load_map(Path::new("city.txt"))
            .err()
            .unwrap()
            .contains("must be"));
        let dir = std::env::temp_dir().join(format!("bm-world-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let junk = dir.join("junk.json");
        std::fs::write(&junk, "not json").unwrap();
        assert!(load_map(&junk).is_err());
        let cfg = Config {
            map: Some(junk.to_string_lossy().into()),
            ..Config::default()
        };
        assert!(backend_for(&cfg).is_err());
        assert!(backend_for(&Config::default()).unwrap().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cache_files_name_their_city() {
        let dir = temp("place");
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("city_123_v3.json");
        // No meta file: the id is known, the name is the fallback.
        let p = place_of(&f, "Fallback");
        assert_eq!((p.osm_id, p.display_name.as_str()), (123, "Fallback"));
        std::fs::write(
            dir.join("city_123.meta.json"),
            r#"{"osm_type":"relation","osm_id":123,"display_name":"Mohammedia, Morocco"}"#,
        )
        .unwrap();
        assert_eq!(place_of(&f, "x").display_name, "Mohammedia, Morocco");
        // Any other file name cannot be downloaded by players.
        assert_eq!(place_of(Path::new("/maps/city.osm.pbf"), "city").osm_id, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn modes() {
        assert_eq!(parse_mode("casual"), GameMode::Casual);
        assert_eq!(parse_mode("sandbox"), GameMode::Sandbox);
        assert_eq!(parse_mode("realistic"), GameMode::Realistic);
    }

    use busmanager_proto::Command;
    use busmanager_sim::linecmd::test_map;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bm-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn backend() -> SimBackend {
        SimBackend::new(test_map(), GameMode::Sandbox, "Testville", "Save Test")
    }

    fn buses(b: &SimBackend) -> usize {
        b.host()
            .world()
            .resource::<busmanager_sim::fleet::Fleet>()
            .buses
            .len()
    }

    fn buy_one(b: &mut SimBackend) {
        for row in 0..12 {
            for col in 0..12 {
                let _ = b.apply(1, &Command::PlaceItem { item: 0, col, row });
            }
        }
        b.apply(
            1,
            &Command::BuyBus {
                spec: 0,
                qty: 1,
                home: 0,
                equipment: 0,
                paint: None,
            },
        )
        .unwrap();
    }

    #[test]
    fn the_game_continues_after_a_restart() {
        let dir = temp("restart");
        let path = dir.join(SAVE_FILE);
        let mut a = backend().with_save(path.clone()).unwrap();
        buy_one(&mut a);
        assert_eq!(buses(&a), 1);
        assert!(a.save().unwrap().unwrap().contains("saved"));
        let b = backend().with_save(path.clone()).unwrap();
        assert_eq!(buses(&b), 1);
        // The snapshot players get is the same game, as JSON.
        let mut b = b;
        let snap: serde_json::Value = serde_json::from_slice(&b.snapshot().unwrap()).unwrap();
        assert_eq!(snap["company_name"], "Save Test");
        assert_eq!(snap["buses"].as_array().unwrap().len(), 1);
        // A second save keeps the first as a backup.
        b.save().unwrap();
        assert!(path.with_extension("json.bak").exists());
        assert!(!path.with_extension("json.tmp").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_broken_save_stops_the_server_instead_of_being_overwritten() {
        let dir = temp("broken");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(SAVE_FILE);
        std::fs::write(&path, "{ not a save").unwrap();
        let err = backend().with_save(path.clone()).err().unwrap();
        assert!(err.contains("not a Bus Manager save"), "{err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not a save");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn without_a_save_path_nothing_is_written() {
        let mut b = backend();
        assert_eq!(b.save(), Ok(None));
    }
}
