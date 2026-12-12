//! The game world behind the room: the same simulation the game runs, without a window.

use std::fs::File;
use std::path::Path;

use busmanager_proto::{Command, PlayerId};
use busmanager_sim::host::{Applied, Host};
use busmanager_sim::osm::{self, MapData};
use busmanager_sim::session::{GameMode, Place};

use crate::config::Config;
use crate::room::Backend;

pub struct SimBackend(Host);

impl Backend for SimBackend {
    fn apply(&mut self, player: PlayerId, command: &Command) -> Result<Option<String>, String> {
        match self.0.apply(player, command) {
            Applied::Done(text) => Ok(text),
            Applied::Refused(why) => Err(why),
        }
    }

    fn tick(&mut self, dt: f32) {
        self.0.tick(dt);
    }
}

impl SimBackend {
    pub fn new(map: MapData, mode: GameMode, city: &str, company: &str) -> SimBackend {
        let place = Place {
            osm_type: "relation".into(),
            osm_id: 0,
            display_name: city.to_string(),
        };
        SimBackend(Host::new(map, mode, place, company))
    }

    pub fn host(&self) -> &Host {
        &self.0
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
    Ok(Some(Box::new(SimBackend::new(
        map,
        parse_mode(&cfg.mode),
        &city,
        &cfg.company,
    ))))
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
    fn modes() {
        assert_eq!(parse_mode("casual"), GameMode::Casual);
        assert_eq!(parse_mode("sandbox"), GameMode::Sandbox);
        assert_eq!(parse_mode("realistic"), GameMode::Realistic);
    }
}
