//! Customer reviews: data and the reputation score (writing the reviews and the panel are in the game).

use crate::{
    company::Company,
    core::{Economy, StopQueues},
    fleet::Fleet,
    lines::Lines,
    ops::GameClock,
    osm::MapData,
    stopup::StopUpgrades,
};
use bevy_ecs::prelude::*;
use bevy_math::*;
use serde::{Deserialize, Serialize};

pub const KEEP: usize = 60;
pub const START_SCORE: f32 = 3.5;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Review {
    pub day: u64,
    pub stars: u8,
    pub author: String,
    pub text: String,
}

#[derive(Resource)]
pub struct Reviews {
    pub list: Vec<Review>,
    /// Running average of the stars (recent reviews count more).
    pub score: f32,
    pub total: u32,
    pub open: bool,
    pub version: u32,
    pub last_hour: u64,
    pub last_boarded: u64,
    pub seed: u64,
}

impl Default for Reviews {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            score: START_SCORE,
            total: 0,
            open: false,
            version: 0,
            last_hour: u64::MAX,
            last_boarded: 0,
            seed: 0x2545_F491_4F6C_DD1D,
        }
    }
}

impl Reviews {
    /// Good reviews bring riders, bad ones scare them away: 0.88 (1 star) .. 1.12 (5 stars).
    pub fn demand_mult(&self) -> f32 {
        1.0 + 0.06 * (self.score - 3.0)
    }

    pub fn push(&mut self, r: Review) {
        self.score = self.score * 0.94 + r.stars as f32 * 0.06;
        self.total += 1;
        self.list.push(r);
        let cut = self.list.len().saturating_sub(KEEP);
        self.list.drain(..cut);
        self.version += 1;
    }

    pub fn rand(&mut self) -> f32 {
        // xorshift
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.seed = x;
        ((x >> 40) as f32) / (1u64 << 24) as f32
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        let i = (self.rand() * items.len() as f32) as usize;
        &items[i.min(items.len() - 1)]
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct ReviewsSave {
    #[serde(default)]
    pub list: Vec<Review>,
    #[serde(default)]
    pub score: f32,
    #[serde(default)]
    pub total: u32,
}

pub fn collect(r: &Reviews) -> ReviewsSave {
    ReviewsSave {
        list: r.list.clone(),
        score: r.score,
        total: r.total,
    }
}

pub fn restore(s: &ReviewsSave) -> Reviews {
    let mut r = Reviews::default();
    if s.score > 0.5 {
        r.score = s.score.clamp(1.0, 5.0);
    }
    r.list = s.list.clone();
    r.total = s.total;
    r
}

pub const FIRST: [&str; 16] = [
    "Maya", "Omar", "Lena", "Yusuf", "Sofia", "Karim", "Nora", "Daniel", "Amira", "Tom", "Ines",
    "Hugo", "Layla", "Marco", "Eva", "Samir",
];
pub const LAST: [&str; 14] = [
    "B.", "K.", "M.", "R.", "S.", "T.", "L.", "H.", "D.", "N.", "A.", "F.", "G.", "Z.",
];

/// What riders can talk about, with the sentiment the current state gives it.
pub enum Aspect {
    Crowd(usize, f32),
    Clean(String, f32),
    Condition(String, f32),
    Price(String, f64),
    Comfort(String),
    Shelter(usize),
    Equip(String, u8),
    Bare(String, u8),
    Worn(String, u8),
}

pub fn review_text(a: &Aspect, map: &MapData, company: &str, stars: u8) -> String {
    let stop = |i: usize| {
        map.stops
            .get(i)
            .map_or("the stop".to_string(), |s| s.name.clone())
    };
    match a {
        Aspect::Crowd(i, _) if stars <= 2 => {
            format!(
                "Waited ages at {}, the platform is packed. {company}, add more buses!",
                stop(*i)
            )
        }
        Aspect::Crowd(i, _) => format!("Never a long wait at {}. Buses come often.", stop(*i)),
        Aspect::Clean(p, _) if stars <= 2 => {
            format!("Bus {p} was filthy. Please clean your buses.")
        }
        Aspect::Clean(p, _) => format!("Spotless bus ({p}). Nice job, {company}."),
        Aspect::Condition(p, _) if stars <= 2 => {
            format!("Bus {p} rattles and smells of oil. It needs a service.")
        }
        Aspect::Condition(p, _) => format!("Well kept bus ({p}), smooth ride."),
        Aspect::Price(l, _) if stars <= 2 => format!("{l} is far too expensive for what it is."),
        Aspect::Price(l, _) => format!("Cheap tickets on {l}, I ride it every day."),
        Aspect::Comfort(p) => format!("Comfy seats and air conditioning on {p}!"),
        Aspect::Equip(p, 5) => format!("Wi-Fi on {p}. I can work on my way in!"),
        Aspect::Equip(p, 4) => format!("USB ports on {p}: my phone arrived fully charged."),
        Aspect::Equip(p, 2) => format!("Clear stop announcements on {p}, even for visitors."),
        Aspect::Equip(p, _) => format!("The info screen on {p} shows the next stops. Very handy."),
        Aspect::Worn(p, 1) => format!("The wipers on {p} smear everything. Scary in the rain."),
        Aspect::Worn(p, 4) => format!("{p} has a broken blinker. Drives like a mystery."),
        Aspect::Worn(p, _) => format!("{p} has dim headlights. Felt unsafe after dark."),
        Aspect::Bare(p, 1) => format!("{p} has no card validator: boarding takes forever."),
        Aspect::Bare(p, _) => {
            format!("{p} has no stop announcements or info screen. I missed my stop.")
        }
        Aspect::Shelter(i) => format!("Finally a proper shelter at {}.", stop(*i)),
    }
}

/// Every game hour a few riders leave a review about something they actually experienced.
#[allow(clippy::too_many_arguments)]
pub fn write_reviews(
    clock: Res<GameClock>,
    eco: Res<Economy>,
    lines: Res<Lines>,
    fleet: Res<Fleet>,
    map: Res<MapData>,
    queues: Res<StopQueues>,
    up: Res<StopUpgrades>,
    company: Res<Company>,
    mut rev: ResMut<Reviews>,
) {
    let hour = (clock.abs / 60.0) as u64;
    if rev.last_hour == u64::MAX {
        rev.last_hour = hour;
        rev.last_boarded = eco.boarded;
        return;
    }
    if hour <= rev.last_hour {
        return;
    }
    rev.last_hour = hour;
    let carried = eco.boarded.saturating_sub(rev.last_boarded);
    rev.last_boarded = eco.boarded;
    // One review per 25 riders, at most 3 an hour, plus a chance for a little more
    let mut n = (carried / 25).min(3) as usize;
    if carried > 0 && rev.rand() < 0.3 {
        n += 1;
    }
    let day = hour / 24;
    for _ in 0..n.min(3) {
        let mut aspects: Vec<Aspect> = Vec::new();
        // busiest stop that a line serves
        let served: Vec<usize> = lines
            .0
            .iter()
            .flat_map(|l| l.route.stop_at.iter().flatten().copied())
            .collect();
        if let Some(&i) = served.iter().max_by(|&&a, &&b| {
            let w = |i: usize| queues.waiting.get(i).copied().unwrap_or(0.0);
            w(a).total_cmp(&w(b))
        }) {
            let r = queues.waiting.get(i).copied().unwrap_or(0.0) / up.cap(i);
            if !(0.12..=0.55).contains(&r) {
                aspects.push(Aspect::Crowd(i, r));
            }
            if up.level(i) > 0 {
                aspects.push(Aspect::Shelter(i));
            }
        }
        let running: Vec<_> = fleet.buses.iter().filter(|b| b.line.is_some()).collect();
        if !running.is_empty() {
            let b = running[(rev.rand() * running.len() as f32) as usize % running.len()];
            if b.clean < 45.0 || b.clean > 85.0 {
                aspects.push(Aspect::Clean(b.plate.clone(), b.clean));
            }
            if b.condition < 45.0 || b.condition > 80.0 {
                aspects.push(Aspect::Condition(b.plate.clone(), b.condition));
            }
            if b.has_upgrade(2) {
                aspects.push(Aspect::Comfort(b.plate.clone()));
            }
            for k in [5u8, 4, 2, 3] {
                let needs = (1u16 << k) & crate::fleet::NEEDS_IBIS != 0;
                if b.has_equipment(k as usize) && (!needs || b.has_equipment(0)) {
                    aspects.push(Aspect::Equip(b.plate.clone(), k));
                }
            }
            for k in [1u8, 4, 5] {
                if b.parts[k as usize] < 30.0 {
                    aspects.push(Aspect::Worn(b.plate.clone(), k));
                }
            }
            if !b.has_equipment(1) {
                aspects.push(Aspect::Bare(b.plate.clone(), 1));
            } else if !b.has_equipment(0) {
                aspects.push(Aspect::Bare(b.plate.clone(), 0));
            }
        }
        for l in &lines.0 {
            if l.fare > 2.5 || l.fare < 1.0 {
                aspects.push(Aspect::Price(l.name.clone(), l.fare));
            }
        }
        if aspects.is_empty() {
            // nothing special: an ordinary ride
            let stars = if rev.rand() < 0.5 { 3 } else { 4 };
            let author = format!("{} {}", rev.pick(&FIRST), rev.pick(&LAST));
            let text = if stars == 3 {
                "Does the job. Nothing special."
            } else {
                "Reliable and on time."
            };
            rev.push(Review {
                day,
                stars,
                author,
                text: text.into(),
            });
            continue;
        }
        let a = rev.pick(&aspects);
        let good = match a {
            Aspect::Crowd(_, r) => *r < 0.12,
            Aspect::Clean(_, c) => *c > 85.0,
            Aspect::Condition(_, c) => *c > 80.0,
            Aspect::Price(_, f) => *f < 1.0,
            Aspect::Comfort(_) | Aspect::Shelter(_) | Aspect::Equip(..) => true,
            Aspect::Bare(..) | Aspect::Worn(..) => false,
        };
        let stars = if good {
            4 + (rev.rand() < 0.5) as u8
        } else {
            1 + (rev.rand() < 0.5) as u8
        };
        let text = review_text(a, &map, &company.name, stars);
        let author = format!("{} {}", rev.pick(&FIRST), rev.pick(&LAST));
        rev.push(Review {
            day,
            stars,
            author,
            text,
        });
    }
}
