//! Server settings: command line first, then environment variables (handy for Docker and
//! Pterodactyl), then defaults.

use busmanager_proto::{DEFAULT_PORT, MAX_PLAYERS};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub bind: String,
    pub port: u16,
    /// Empty = no password.
    pub password: String,
    pub max_players: usize,
    pub name: String,
    /// A map file (`.osm.pbf`, or an Overpass `.json` like the game saves). None = lobby only.
    pub map: Option<String>,
    /// casual, realistic or sandbox.
    pub mode: String,
    /// The company name of the shared company.
    pub company: String,
    /// Folder for the save file.
    pub data: String,
    /// Minutes between saves while people play (0 = only when the last player leaves and at stop).
    pub autosave_min: u32,
    /// Seconds between world snapshots sent to everyone (0 = only to players who join).
    pub sync_secs: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            bind: "0.0.0.0".into(),
            port: DEFAULT_PORT,
            password: String::new(),
            max_players: MAX_PLAYERS,
            name: "Bus Manager server".into(),
            map: None,
            mode: "realistic".into(),
            company: "Co-op Buses".into(),
            data: "data".into(),
            autosave_min: 5,
            sync_secs: 10,
        }
    }
}

pub const HELP: &str = "\
Bus Manager dedicated server

Usage: busmanager-server [options]
  --port <n>          TCP port to listen on (default 26500, env BM_PORT)
  --bind <address>    address to listen on (default 0.0.0.0, env BM_BIND)
  --password <text>   password players must give (default none, env BM_PASSWORD)
  --max-players <n>   1 to 8 (default 8, env BM_MAX_PLAYERS)
  --name <text>       server name shown in the console (env BM_NAME)
  --map <file>        city map to play on: .osm.pbf or Overpass .json (env BM_MAP);
                      without it the server is a lobby only
  --mode <mode>       casual, realistic or sandbox (default realistic, env BM_MODE)
  --company <text>    name of the shared company (env BM_COMPANY)
  --data <folder>     where the save file lives (default data, env BM_DATA)
  --autosave <min>    minutes between saves, 0 = only at the end (default 5, env BM_AUTOSAVE)
  --sync <seconds>    send everyone a fresh world snapshot this often, 0 = only on join
                      (default 10, env BM_SYNC)
  --help              this text

Console commands while running: help, players, say <text>, kick <name>, pause, resume, speed <1-3>, save, stop";

/// What the command line asked for.
#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    Run(Config),
    Help,
}

/// `args` without the program name; `env` looks a variable up.
pub fn parse(args: &[String], env: impl Fn(&str) -> Option<String>) -> Result<Parsed, String> {
    let mut cfg = Config::default();
    if let Some(v) = env("BM_PORT") {
        cfg.port = port(&v)?;
    }
    if let Some(v) = env("BM_BIND") {
        cfg.bind = v;
    }
    if let Some(v) = env("BM_PASSWORD") {
        cfg.password = v;
    }
    if let Some(v) = env("BM_MAX_PLAYERS") {
        cfg.max_players = players(&v)?;
    }
    if let Some(v) = env("BM_NAME") {
        cfg.name = v;
    }
    if let Some(v) = env("BM_MAP") {
        cfg.map = Some(v).filter(|v| !v.is_empty());
    }
    if let Some(v) = env("BM_MODE") {
        cfg.mode = mode(&v)?;
    }
    if let Some(v) = env("BM_COMPANY") {
        cfg.company = v;
    }
    if let Some(v) = env("BM_DATA") {
        cfg.data = v;
    }
    if let Some(v) = env("BM_AUTOSAVE") {
        cfg.autosave_min = number(&v, "autosave minutes", 1440)?;
    }
    if let Some(v) = env("BM_SYNC") {
        cfg.sync_secs = number(&v, "sync seconds", 3600)?;
    }
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |what: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{what} needs a value"))
        };
        match a.as_str() {
            "--help" | "-h" => return Ok(Parsed::Help),
            "--port" => cfg.port = port(&value("--port")?)?,
            "--bind" => cfg.bind = value("--bind")?,
            "--password" => cfg.password = value("--password")?,
            "--max-players" => cfg.max_players = players(&value("--max-players")?)?,
            "--name" => cfg.name = value("--name")?,
            "--map" => cfg.map = Some(value("--map")?),
            "--mode" => cfg.mode = mode(&value("--mode")?)?,
            "--company" => cfg.company = value("--company")?,
            "--data" => cfg.data = value("--data")?,
            "--autosave" => {
                cfg.autosave_min = number(&value("--autosave")?, "autosave minutes", 1440)?
            }
            "--sync" => cfg.sync_secs = number(&value("--sync")?, "sync seconds", 3600)?,
            other => return Err(format!("unknown option {other} (try --help)")),
        }
    }
    Ok(Parsed::Run(cfg))
}

fn number(v: &str, what: &str, max: u32) -> Result<u32, String> {
    match v.trim().parse::<u32>() {
        Ok(n) if n <= max => Ok(n),
        _ => Err(format!("{what} must be 0 to {max}, not {v:?}")),
    }
}

fn mode(v: &str) -> Result<String, String> {
    let m = v.trim().to_ascii_lowercase();
    match m.as_str() {
        "casual" | "realistic" | "sandbox" => Ok(m),
        _ => Err(format!(
            "mode must be casual, realistic or sandbox, not {v:?}"
        )),
    }
}

fn port(v: &str) -> Result<u16, String> {
    v.trim()
        .parse::<u16>()
        .map_err(|_| format!("{v:?} is not a port number (0-65535)"))
}

fn players(v: &str) -> Result<usize, String> {
    match v.trim().parse::<usize>() {
        Ok(n) if (1..=MAX_PLAYERS).contains(&n) => Ok(n),
        _ => Err(format!("max players must be 1 to {MAX_PLAYERS}, not {v:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str], env: &[(&str, &str)]) -> Result<Parsed, String> {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let env: Vec<(String, String)> = env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        parse(&args, |k| {
            env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())
        })
    }

    #[test]
    fn defaults() {
        assert_eq!(run(&[], &[]), Ok(Parsed::Run(Config::default())));
    }

    #[test]
    fn env_then_args_override() {
        let Ok(Parsed::Run(c)) = run(
            &["--port", "1234", "--name", "Mine"],
            &[("BM_PORT", "999"), ("BM_PASSWORD", "pw")],
        ) else {
            panic!()
        };
        assert_eq!(c.port, 1234);
        assert_eq!(c.password, "pw");
        assert_eq!(c.name, "Mine");
    }

    #[test]
    fn world_options() {
        let Ok(Parsed::Run(c)) = run(
            &[
                "--map",
                "city.osm.pbf",
                "--mode",
                "Sandbox",
                "--company",
                "Yoz Bus",
            ],
            &[],
        ) else {
            panic!()
        };
        assert_eq!(c.map.as_deref(), Some("city.osm.pbf"));
        assert_eq!(c.mode, "sandbox");
        assert_eq!(c.company, "Yoz Bus");
        let Ok(Parsed::Run(c)) = run(&["--autosave", "0", "--sync", "3", "--data", "d"], &[])
        else {
            panic!()
        };
        assert_eq!((c.autosave_min, c.sync_secs, c.data.as_str()), (0, 3, "d"));
        assert!(run(&["--sync", "99999"], &[]).is_err());
        assert!(run(&["--autosave", "-1"], &[]).is_err());
        let Ok(Parsed::Run(c)) = run(&[], &[("BM_MAP", "")]) else {
            panic!()
        };
        assert_eq!(c.map, None);
    }

    #[test]
    fn bad_values_are_explained() {
        assert!(run(&["--port", "70000"], &[]).is_err());
        assert!(run(&["--max-players", "9"], &[]).is_err());
        assert!(run(&["--max-players", "0"], &[]).is_err());
        assert!(run(&["--port"], &[]).is_err());
        assert!(run(&["--nope"], &[]).is_err());
        assert!(run(&[], &[("BM_PORT", "x")]).is_err());
        assert!(run(&["--mode", "hard"], &[]).is_err());
        assert_eq!(run(&["--help"], &[]), Ok(Parsed::Help));
    }
}
