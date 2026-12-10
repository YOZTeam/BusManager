//! Anonymous "players online" heartbeat for the website counter (see `server/player-counter`).
//!
//! Every two minutes a background thread sends a random id made at this start of the game (nothing
//! else about the player). The player can switch it off in Options; it also stops when the game exits.

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use bevy::prelude::*;

use crate::settings::Settings;

const DEFAULT_URL: &str = "https://counter.busmanager.yoz-team.online";
const BEAT: Duration = Duration::from_secs(120);

/// The service address without any environment override.
pub fn default_url() -> &'static str {
    DEFAULT_URL
}

/// The service address: `BUSMANAGER_COUNTER_URL`, or the default. Empty = never report.
pub fn url() -> String {
    std::env::var("BUSMANAGER_COUNTER_URL").unwrap_or_else(|_| DEFAULT_URL.to_string())
}

/// A random-looking id, different at every start and not stored anywhere.
pub fn session_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut h = DefaultHasher::new();
    (nanos, std::process::id(), std::thread::current().id()).hash(&mut h);
    let a = h.finish();
    a.hash(&mut h);
    nanos.hash(&mut h);
    format!("{a:016x}{:016x}", h.finish())
}

fn send(base: &str, path: &str, id: &str) {
    let body = format!("{{\"id\":\"{id}\"}}");
    let url = format!("{}/{path}", base.trim_end_matches('/'));
    crate::debug::sent(format!("POST {url} {body}"));
    match ureq::post(&url)
        .timeout(Duration::from_secs(6))
        .set("Content-Type", "application/json")
        .send_string(&body)
    {
        Ok(r) => crate::debug::received(format!("{url}: HTTP {}", r.status())),
        Err(e) => crate::debug::failed(format!("{url}: {e}")),
    }
}

#[derive(Resource)]
struct Share(Arc<AtomicBool>);

pub struct CounterPlugin;

impl Plugin for CounterPlugin {
    fn build(&self, app: &mut App) {
        let base = url();
        let on = Arc::new(AtomicBool::new(false));
        if !base.is_empty() {
            let flag = on.clone();
            std::thread::spawn(move || {
                let id = session_id();
                let mut sent = false;
                let mut waited = BEAT;
                loop {
                    std::thread::sleep(Duration::from_secs(2));
                    waited += Duration::from_secs(2);
                    let want = flag.load(Ordering::Relaxed);
                    if want && waited >= BEAT {
                        send(&base, "ping", &id);
                        sent = true;
                        waited = Duration::ZERO;
                    } else if !want && sent {
                        send(&base, "bye", &id);
                        sent = false;
                        waited = BEAT;
                    }
                }
            });
        }
        app.insert_resource(Share(on)).add_systems(Update, follow);
    }
}

fn follow(settings: Res<Settings>, share: Res<Share>) {
    if settings.is_changed() {
        share.0.store(settings.share_online, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_ids_are_32_hex_characters_and_differ() {
        let (a, b) = (session_id(), session_id());
        assert_eq!(a.len(), 32);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }
}
