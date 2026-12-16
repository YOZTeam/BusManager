//! A whole game as plain data: what a save file holds, and what the server sends a joining player.
//! Reading it back into a world needs no window (see `host`).

use bevy_ecs::prelude::*;
use bevy_math::Vec2;
use serde::{Deserialize, Serialize};

use crate::{
    company::Company,
    core::Economy,
    fleet::{Catalog, Fleet},
    lines::{restore_wp, Lines, SavedWp},
    ops::{Driver, GameClock, Staff, Timetable, Trips},
    osm::MapData,
    session::{GameMode, Place, Session},
};

pub const SAVE_VERSION: u32 = 1;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Clone, Serialize, Deserialize)]
pub struct LineSave {
    pub name: String,
    pub timetable: Timetable,
    pub recipe: Vec<SavedWp>,
    pub income: f64,
    pub cost: f64,
    #[serde(default = "crate::finance::default_fare")]
    pub fare: f64,
    #[serde(default)]
    pub rules: Vec<crate::stoprules::StopRule>,
    #[serde(default)]
    pub on_time: u32,
    #[serde(default)]
    pub late: u32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct BusSave {
    pub plate: String,
    pub spec: String,
    pub fuel: f32,
    pub condition: f32,
    pub clean: f32,
    pub assigned: Option<usize>,
    /// Accent and trim colour indices of the custom paint.
    #[serde(default)]
    pub paint_extra: Option<(u8, u8)>,
    /// Decal picture id of the custom paint (0 = none).
    #[serde(default)]
    pub paint_livery: u8,
    /// Custom paint: (r, g, b, pattern).
    #[serde(default)]
    pub paint: Option<(u8, u8, u8, u8)>,
    /// Depot the bus lives in (0 = main depot).
    #[serde(default)]
    pub home: usize,
    #[serde(default)]
    pub upgrades: u8,
    #[serde(default)]
    pub equipment: u16,
    #[serde(default = "full_parts")]
    pub parts: [f32; 7],
}

pub fn full_parts() -> [f32; 7] {
    [100.0; 7]
}

#[derive(Clone, Serialize, Deserialize)]
pub struct SaveData {
    pub version: u32,
    pub saved_at: u64,
    pub company_name: String,
    pub company_logo: String,
    /// Drawn contract signature (run-length encoded) and whether it is used.
    #[serde(default)]
    pub company_signature: Vec<u8>,
    #[serde(default)]
    pub company_sign_drawn: bool,
    pub mode: GameMode,
    pub place: Place,
    /// Extra cities merged into the map (empty in older saves).
    #[serde(default)]
    pub extra_cities: Vec<Place>,
    /// Map tiles: centre of tile (0, 0), tiles opened, researches done per direction (N, E, S, W)
    /// and the direction in progress.
    #[serde(default)]
    pub tile_origin: Option<(f64, f64)>,
    #[serde(default)]
    pub tiles: Vec<(i32, i32)>,
    /// Old saves: tiles researched along the four arms.
    #[serde(default)]
    pub research_dirs: [u8; 4],
    #[serde(default)]
    pub research_dir_active: Option<(usize, f64)>,
    #[serde(default)]
    pub research_tiles: Vec<(i32, i32)>,
    #[serde(default)]
    pub research_tile_active: Option<((i32, i32), f64)>,
    pub clock_abs: f64,
    pub last_day: u64,
    pub money: f64,
    pub income: f64,
    pub costs: f64,
    pub boarded: u64,
    pub missions_done: usize,
    /// Whether the Missions panel was expanded (None in older saves = default).
    #[serde(default)]
    pub missions_open: Option<bool>,
    /// Set by a server: the map data its players must have too (see `MapData::fingerprint`).
    #[serde(default)]
    pub map_fingerprint: Option<u64>,
    pub served: u32,
    pub missed: u32,
    pub lines: Vec<LineSave>,
    pub buses: Vec<BusSave>,
    pub fleet_next_id: u32,
    /// Built stand slots; `None` in saves from before the depot could be built (everything built).
    #[serde(default)]
    pub stands: Option<Vec<bool>>,
    #[serde(default)]
    pub lot_level: u8,
    /// Depot position on the map; `None` in older saves (the game picks the default spot).
    #[serde(default)]
    pub depot: Option<(f32, f32)>,
    #[serde(default)]
    pub rooms: Vec<bool>,
    /// Everything built on the lot: (item code, column, row). `None` in saves from before free placement.
    #[serde(default)]
    pub placed: Option<Vec<(u8, i32, i32)>>,
    /// Finished research (by `research::TECHS` index); empty in older saves.
    #[serde(default)]
    pub research_done: Vec<bool>,
    /// Own bus stations: (x, y, name), in build order.
    #[serde(default)]
    pub stations: Vec<(f32, f32, String)>,
    /// Positions in `stations` of the ones that were demolished.
    #[serde(default)]
    pub stations_gone: Vec<usize>,
    #[serde(default)]
    pub ext_depots: Vec<crate::extdepot::ExtSave>,
    #[serde(default)]
    pub finance: crate::finance::FinSave,
    #[serde(default)]
    pub stop_upgrades: Vec<(usize, u8)>,
    #[serde(default)]
    pub reviews: crate::reviews::ReviewsSave,
    #[serde(default)]
    pub roster: crate::roster::RosterSave,
    #[serde(default)]
    pub contracts: crate::contracts::ContractsSave,
    #[serde(default)]
    pub inspectors: crate::inspect::InspectSave,
    #[serde(default)]
    pub social: crate::social::SocialSave,
    #[serde(default)]
    pub stock: crate::stock::StockSave,
    #[serde(default)]
    pub stop_names: Vec<(usize, String)>,
    /// Research in progress: (tech, finishing game minute).
    #[serde(default)]
    pub research_active: Option<(usize, f64)>,
    pub drivers: Vec<Driver>,
    pub candidates: Vec<Driver>,
    pub staff_next_id: u32,
    #[serde(default)]
    pub crew: crate::crew::Crew,
}

impl SaveData {
    /// A number that changes when what the players built or bought differs (buses, lines, rooms,
    /// stations, research, staff), and not with the everyday running of the company. Two games that
    /// followed the same commands give the same number; it tells a client that it has drifted.
    pub fn structure(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        let mut feed = |v: u64| {
            for b in v.to_le_bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
        };
        feed(self.buses.len() as u64);
        feed(self.lines.len() as u64);
        feed(self.fleet_next_id as u64);
        feed(self.staff_next_id as u64);
        feed(self.drivers.len() as u64);
        feed(self.lot_level as u64);
        feed(self.stations.len() as u64);
        feed(self.stations_gone.len() as u64);
        feed(self.ext_depots.len() as u64);
        for d in self.research_done.iter() {
            feed(*d as u64);
        }
        for b in self.stands.iter().flatten() {
            feed(*b as u64);
        }
        for (code, x, y) in self.placed.iter().flatten() {
            feed(*code as u64);
            feed(*x as u64);
            feed(*y as u64);
        }
        h
    }

    pub fn day(&self) -> u64 {
        (self.clock_abs / 1440.0) as u64 + 1
    }
    pub fn money(&self) -> f64 {
        self.money
    }
}

/// Things only the game knows about; the caller passes them in.
#[derive(Default)]
pub struct Extras {
    /// The drawn contract signature, already encoded.
    pub signature: Vec<u8>,
    pub missions_done: usize,
    pub missions_open: Option<bool>,
    pub stop_names: Vec<(usize, String)>,
    /// Lines whose roads are not on the map right now; they are kept and saved again.
    pub lost_lines: Vec<LineSave>,
}

pub fn collect(world: &World, extras: Extras) -> Option<SaveData> {
    let session = world.get_resource::<Session>()?;
    let company = world.get_resource::<Company>()?;
    let clock = world.get_resource::<GameClock>()?;
    let eco = world.get_resource::<Economy>()?;
    let lines = world.get_resource::<Lines>()?;
    let fleet = world.get_resource::<Fleet>()?;
    let staff = world.get_resource::<Staff>()?;
    let trips = world.get_resource::<Trips>()?;
    let catalog = world.get_resource::<Catalog>()?;
    let research = world.get_resource::<crate::research::Research>()?;
    Some(SaveData {
        version: SAVE_VERSION,
        saved_at: now(),
        company_name: company.name.clone(),
        company_logo: company.logo.clone(),
        company_signature: extras.signature,
        company_sign_drawn: company.sign_drawn,
        mode: session.mode,
        place: session.place.clone(),
        extra_cities: session.extra.clone(),
        tile_origin: session.tile_origin,
        tiles: session.tiles.clone(),
        research_dirs: [0; 4],
        research_dir_active: None,
        research_tiles: research.grid.clone(),
        research_tile_active: research.tile_active,
        clock_abs: clock.abs,
        last_day: clock.last_day,
        money: eco.money,
        income: eco.income,
        costs: eco.costs,
        boarded: eco.boarded,
        missions_done: extras.missions_done,
        missions_open: extras.missions_open,
        map_fingerprint: None,
        served: trips.served_total,
        missed: trips.missed_total,
        lines: lines
            .0
            .iter()
            .map(|l| LineSave {
                name: l.name.clone(),
                timetable: l.timetable,
                recipe: l.recipe.clone(),
                income: l.income,
                cost: l.cost,
                fare: l.fare,
                rules: l.rules.clone(),
                on_time: l.on_time,
                late: l.late,
            })
            .chain(extras.lost_lines)
            .collect(),
        buses: fleet
            .buses
            .iter()
            .map(|b| BusSave {
                home: b.home,
                upgrades: b.upgrades,
                equipment: b.equipment,
                parts: b.parts,
                plate: b.plate.clone(),
                spec: catalog
                    .0
                    .get(b.spec)
                    .map(|s| s.name.clone())
                    .unwrap_or_default(),
                fuel: b.fuel,
                condition: b.condition,
                clean: b.clean,
                assigned: b.assigned,
                paint: b.paint.map(|p| (p.rgb.0, p.rgb.1, p.rgb.2, p.pattern)),
                paint_extra: b.paint.map(|p| (p.accent, p.trim)),
                paint_livery: b.paint.map(|p| p.livery).unwrap_or(0),
            })
            .collect(),
        fleet_next_id: fleet.next_id,
        depot: world
            .get_resource::<crate::ops::DepotSite>()
            .map(|d| (d.pos.x, d.pos.y)),
        stands: Some(Vec::new()),
        lot_level: fleet.lot_level,
        rooms: Vec::new(),
        research_done: research.done.to_vec(),
        stations: world
            .get_resource::<crate::stations::Stations>()
            .map(|s| {
                s.own
                    .iter()
                    .map(|o| (o.pos.x, o.pos.y, o.name.clone()))
                    .collect()
            })
            .unwrap_or_default(),
        roster: world
            .get_resource::<crate::roster::Roster>()
            .map(crate::roster::collect)
            .unwrap_or_default(),
        contracts: world
            .get_resource::<crate::contracts::Contracts>()
            .map(crate::contracts::collect)
            .unwrap_or_default(),
        stop_names: extras.stop_names,
        stock: world
            .get_resource::<crate::stock::Stock>()
            .map(crate::stock::collect)
            .unwrap_or_default(),
        social: world
            .get_resource::<crate::social::Feed>()
            .map(crate::social::collect)
            .unwrap_or_default(),
        inspectors: world
            .get_resource::<crate::inspect::Inspectors>()
            .map(crate::inspect::collect)
            .unwrap_or_default(),
        reviews: world
            .get_resource::<crate::reviews::Reviews>()
            .map(crate::reviews::collect)
            .unwrap_or_default(),
        stop_upgrades: world
            .get_resource::<crate::stopup::StopUpgrades>()
            .map(crate::stopup::collect)
            .unwrap_or_default(),
        finance: world
            .get_resource::<crate::finance::Finance>()
            .map(crate::finance::collect)
            .unwrap_or_default(),
        ext_depots: world
            .get_resource::<crate::extdepot::ExtDepots>()
            .map(crate::extdepot::collect)
            .unwrap_or_default(),
        stations_gone: world
            .get_resource::<crate::stations::Stations>()
            .map(|s| {
                s.own
                    .iter()
                    .enumerate()
                    .filter(|(_, o)| o.gone)
                    .map(|(i, _)| i)
                    .collect()
            })
            .unwrap_or_default(),
        research_active: research.active,
        placed: Some(
            fleet
                .placed
                .iter()
                .map(|p| (p.item.code(), p.c, p.r))
                .collect(),
        ),
        drivers: staff
            .drivers
            .iter()
            .map(|d| Driver {
                bus: None,
                ..d.clone()
            })
            .collect(),
        candidates: staff.candidates.clone(),
        staff_next_id: staff.next_id,
        crew: world
            .get_resource::<crate::crew::Crew>()
            .cloned()
            .unwrap_or_default(),
    })
}

/// What a restore could not put back by itself: the game keeps these.
pub struct Leftovers {
    /// Lines whose roads are not on the loaded map yet.
    pub lost: Vec<LineSave>,
    /// Stop names the players chose.
    pub names: std::collections::HashMap<usize, String>,
}

/// Puts a save into a world that was just made (same resources as `Host::new`).
pub fn restore(world: &mut World, data: &SaveData) -> Leftovers {
    let mut map = world.remove_resource::<MapData>().expect("map");
    crate::stations::restore(world, &mut map, &data.stations, &data.stations_gone);
    let mut depot = *world.resource::<crate::ops::DepotSite>();
    if let Some((x, y)) = data.depot {
        if let Some((node, pos)) = map.nearest_node(Vec2::new(x, y), 100.0) {
            depot = crate::ops::DepotSite { node, pos };
            world.insert_resource(depot);
        }
    }
    let catalog = world.remove_resource::<Catalog>().expect("catalog");

    let mut lines = Lines::default();
    let mut lost: Vec<LineSave> = Vec::new();
    let mut map_idx: Vec<Option<usize>> = Vec::new();
    for ls in &data.lines {
        let items: Option<Vec<_>> = ls.recipe.iter().map(|w| restore_wp(&map, w)).collect();
        let idx = lines.0.len();
        let built = items.and_then(|items| {
            crate::lines::build_line(
                &map,
                &depot,
                &items,
                ls.name.clone(),
                crate::lines::palette(idx),
                ls.timetable,
                ls.recipe.clone(),
            )
        });
        match built {
            Some(mut l) => {
                l.income = ls.income;
                l.cost = ls.cost;
                l.rules = crate::stoprules::fit(&l.route, &ls.rules);
                l.on_time = ls.on_time;
                l.late = ls.late;
                l.fare = ls
                    .fare
                    .clamp(crate::finance::MIN_FARE, crate::finance::MAX_FARE);
                map_idx.push(Some(lines.0.len()));
                lines.0.push(l);
            }
            None => {
                map_idx.push(None);
                lost.push(ls.clone());
            }
        }
    }

    let mut fleet = Fleet::default();
    fleet.lot_level = data.lot_level.min(2);
    if let Some(list) = &data.placed {
        for (code, c, r) in list {
            if let Some(item) = crate::fleet::Item::from_code(*code) {
                fleet
                    .placed
                    .push(crate::fleet::Placed { item, c: *c, r: *r });
            }
        }
    } else if let Some(st) = &data.stands {
        fleet.placed = crate::fleet::migrate_old_layout(st, &data.rooms);
    } else {
        // Very old saves: the whole old lot was built.
        fleet.placed = crate::fleet::migrate_old_layout(&[true; 16], &[]);
        fleet.lot_level = 2;
    }
    let ext = crate::extdepot::restore(&map, &data.ext_depots);
    fleet.ext_stands = ext.list.iter().map(|d| d.stands).collect();
    for b in &data.buses {
        let spec = catalog.0.iter().position(|s| s.name == b.spec).unwrap_or(0);
        let home = if b.home <= ext.list.len() { b.home } else { 0 };
        let Some(id) = fleet.add_at(home, spec, None, 100.0, 100.0, 100.0) else {
            continue;
        };
        if let Some(fb) = fleet.get_mut(id) {
            fb.plate = b.plate.clone();
            fb.fuel = b.fuel;
            fb.condition = b.condition;
            fb.clean = b.clean;
            fb.upgrades = b.upgrades & 0b111;
            fb.equipment = crate::fleet::normalize_equipment(b.equipment);
            fb.parts = b.parts.map(|h| h.clamp(0.0, 100.0));
            let (accent, trim) = b.paint_extra.unwrap_or((0, 0));
            fb.paint = b.paint.map(|(r, g, bl, pattern)| crate::fleet::Paint {
                rgb: (r, g, bl),
                pattern: pattern.min(4),
                accent: accent.min(crate::fleet::PAINTS.len() as u8),
                trim: trim.min(crate::fleet::PAINTS.len() as u8),
                livery: b.paint_livery,
            });
            fb.assigned = b.assigned.and_then(|a| map_idx.get(a).copied().flatten());
        }
    }
    fleet.next_id = fleet.next_id.max(data.fleet_next_id);

    let mut staff = Staff::default();
    staff.drivers = data.drivers.clone();
    staff.candidates = data.candidates.clone();
    staff.next_id = data.staff_next_id;
    staff.version += 1;

    world.insert_resource(ext);
    world.insert_resource(crate::finance::restore(&data.finance));
    world.insert_resource(crate::reviews::restore(&data.reviews));
    world.insert_resource(crate::roster::restore(&data.roster));
    world.insert_resource(crate::contracts::restore(&data.contracts));
    world.insert_resource(crate::inspect::restore(&data.inspectors));
    {
        let mut crew = data.crew.clone();
        if crew.candidates.is_empty() {
            crew.refresh(data.day());
        }
        world.insert_resource(crew);
    }
    world.insert_resource(crate::social::restore(&data.social));
    world.insert_resource(crate::stock::restore(&data.stock));
    let stop_count = map.stops.len();
    world.insert_resource(crate::stopup::restore(&data.stop_upgrades, stop_count));
    let mut names = std::collections::HashMap::new();
    for (i, n) in &data.stop_names {
        if let Some(s) = map.stops.get_mut(*i) {
            s.name = n.clone();
            names.insert(*i, n.clone());
        }
    }
    world.insert_resource(map);
    world.insert_resource(catalog);
    world.insert_resource(lines);
    // Research: saved list, plus whatever the lot level of older saves already implies.
    let mut research = crate::research::Research::from_lot_level(fleet.lot_level);
    for (i, d) in data
        .research_done
        .iter()
        .enumerate()
        .take(research.done.len())
    {
        research.done[i] |= *d;
    }
    research.active = data
        .research_active
        .filter(|(i, _)| *i < crate::research::TECHS.len() && !research.done[*i]);
    for t in &data.research_tiles {
        if t.0.abs() <= crate::research::GRID_MAX
            && t.1.abs() <= crate::research::GRID_MAX
            && *t != (0, 0)
            && !research.grid.contains(t)
        {
            research.grid.push(*t);
        }
    }
    for (d, n) in data.research_dirs.iter().enumerate() {
        for k in 1..=(*n).min(crate::research::GRID_MAX as u8) {
            let t = crate::research::dir_tile(d, k);
            if !research.grid.contains(&t) {
                research.grid.push(t);
            }
        }
    }
    research.tile_active = data
        .research_tile_active
        .filter(|(t, _)| !research.grid.contains(t));
    if let (None, Some((d, end))) = (research.tile_active, data.research_dir_active) {
        if d < 4 {
            let k = data.research_dirs[d].saturating_add(1);
            research.tile_active = Some((crate::research::dir_tile(d, k), end));
        }
    }
    world.insert_resource(research);
    world.insert_resource(fleet);
    world.insert_resource(staff);
    if let Some(mut c) = world.get_resource_mut::<GameClock>() {
        c.abs = data.clock_abs;
        c.last_day = data.last_day;
    }
    if let Some(mut e) = world.get_resource_mut::<Economy>() {
        e.money = data.money;
        e.income = data.income;
        e.costs = data.costs;
        e.boarded = data.boarded;
    }
    if let Some(mut t) = world.get_resource_mut::<Trips>() {
        t.served_total = data.served;
        t.missed_total = data.missed;
    }
    Leftovers { lost, names }
}
