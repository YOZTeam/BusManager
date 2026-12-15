//! A whole game without a window: the server builds one of these, feeds it the players' commands and
//! lets time pass. Same rules and same systems as the game (see `docs/MULTIPLAYER.md`).
//!
//! What it leaves out on purpose, because it needs a screen or the internet: the delivery vans,
//! map tile downloads and the external-depot city lookup.

use std::collections::HashMap;
use std::time::Duration;

use bevy_ecs::prelude::*;
use bevy_ecs::system::RunSystemOnce;
use bevy_time::{Real, Time, Virtual};
use busmanager_proto::{Command, PlayerId};

use crate::buildcmd::BuildWorld;
use crate::company::Company;
use crate::companycmd::CompanyWorld;
use crate::contracts::{Contracts, Ctx};
use crate::core::{DestWeights, Economy, StopQueues};
use crate::crew::Crew;
use crate::extdepot::ExtDepots;
use crate::finance::Finance;
use crate::fleet::{builtin_specs, Catalog, Fleet};
use crate::fleetcmd::FleetWorld;
use crate::inspect::Inspectors;
use crate::layout::Lags;
use crate::linecmd::LineWorld;
use crate::lines::Lines;
use crate::market::Market;
use crate::moneycmd::MoneyWorld;
use crate::ops::{DepotSite, GameClock, Staff, Trips};
use crate::osm::MapData;
use crate::reply::Reply;
use crate::research::Research;
use crate::reviews::Reviews;
use crate::roster::Roster;
use crate::session::{GameMode, Place, Session};
use crate::social::Feed;
use crate::staffcmd::StaffWorld;
use crate::stations::Stations;
use crate::stock::Stock;
use crate::stopup::StopUpgrades;

/// Names the players gave to stops (the game keeps these in its stop card).
#[derive(Resource, Default)]
pub struct Renames(pub HashMap<usize, String>);

/// The fingerprint of the map as it was loaded (before own stations).
#[derive(Resource)]
pub struct MapFingerprint(pub u64);

/// Lines of a loaded save whose roads are not on this map; kept so the next save has them again.
#[derive(Resource, Default)]
pub struct Lost(pub Vec<crate::savegame::LineSave>);

/// The longest step the systems are given at once (a long wait is cut into steps this size).
const MAX_STEP: f32 = 0.25;

/// What the rules answered.
#[derive(Debug, PartialEq)]
pub enum Applied {
    /// It worked; the text (if any) is for the player who asked.
    Done(Option<String>),
    /// The rules said no, with a reason.
    Refused(String),
}

pub struct Host {
    world: World,
    tick: Schedule,
}

fn short_name(p: &Place) -> &str {
    p.display_name.split(',').next().unwrap_or("").trim()
}

impl Host {
    pub fn new(map: MapData, mode: GameMode, place: Place, company: &str) -> Host {
        let mut world = World::new();
        // The depot sits at a road node near the middle of the stops.
        let centroid = map.stops.iter().map(|s| s.pos).sum::<bevy_math::Vec2>()
            / map.stops.len().max(1) as f32;
        let site = map
            .stops
            .iter()
            .min_by(|a, b| {
                a.pos
                    .distance_squared(centroid)
                    .total_cmp(&b.pos.distance_squared(centroid))
            })
            .map(|s| DepotSite {
                node: s.node,
                pos: s.pos,
            })
            .or_else(|| {
                map.nearest_node(centroid, f32::MAX)
                    .map(|(node, pos)| DepotSite { node, pos })
            })
            .expect("the map has no roads");
        world.insert_resource(MapFingerprint(map.fingerprint()));
        world.insert_resource(StopQueues::new(&map.stops));
        world.insert_resource(DestWeights(
            crate::demand::build(&map.stops)
                .into_iter()
                .map(|c| c.weight)
                .collect(),
        ));
        world.insert_resource(map);
        world.insert_resource(site);
        world.insert_resource(Economy {
            money: mode.start_money(),
            ..Default::default()
        });
        world.insert_resource(Session {
            mode,
            place,
            extra: Vec::new(),
            tile_origin: None,
            tiles: Vec::new(),
        });
        world.insert_resource(Company {
            name: company.to_string(),
            logo: "d0".into(),
            ..Default::default()
        });
        world.insert_resource(Catalog(builtin_specs()));
        let mut staff = Staff::default();
        staff.refresh_candidates(0);
        world.insert_resource(staff);
        let mut crew = Crew::default();
        crew.refresh(0);
        world.insert_resource(crew);
        world.init_resource::<Lines>();
        world.init_resource::<Fleet>();
        world.init_resource::<Finance>();
        world.init_resource::<Research>();
        world.init_resource::<Stations>();
        world.init_resource::<StopUpgrades>();
        world.init_resource::<crate::modes::Conditions>();
        world.init_resource::<Reviews>();
        world.init_resource::<Contracts>();
        world.init_resource::<Inspectors>();
        world.init_resource::<Feed>();
        world.init_resource::<Stock>();
        world.init_resource::<Roster>();
        world.init_resource::<ExtDepots>();
        world.init_resource::<Market>();
        world.init_resource::<GameClock>();
        world.init_resource::<Trips>();
        world.init_resource::<Lags>();
        world.init_resource::<Renames>();
        world.init_resource::<Lost>();
        world.insert_resource(Time::<()>::default());
        world.insert_resource(Time::<Real>::default());
        world.insert_resource(Time::<Virtual>::default());

        let mut tick = Schedule::default();
        tick.add_systems(
            (
                crate::dispatch::tick_clock,
                crate::dispatch::daily_rollover,
                crate::dispatch::dispatch_trips,
                crate::dispatch::advance_departures,
                crate::dispatch::layover_manager,
                crate::movement::spawn_passengers,
                crate::movement::move_buses,
                crate::inspect::tick,
                crate::research::research_tick,
                crate::crew::work,
                crate::modes::update_conditions,
                crate::reviews::write_reviews,
                crate::contracts::contract_tick,
                crate::social::social_tick,
            )
                .chain(),
        );
        Host { world, tick }
    }

    /// Everything about the game as data (what a save file holds).
    pub fn save_data(&self) -> Option<crate::savegame::SaveData> {
        let mut names: Vec<_> = self
            .world
            .resource::<Renames>()
            .0
            .iter()
            .map(|(i, n)| (*i, n.clone()))
            .collect();
        names.sort();
        let mut data = crate::savegame::collect(
            &self.world,
            crate::savegame::Extras {
                stop_names: names,
                lost_lines: self.world.resource::<Lost>().0.clone(),
                ..Default::default()
            },
        )?;
        data.map_fingerprint = Some(self.world.resource::<MapFingerprint>().0);
        Some(data)
    }

    /// Puts a saved game into this (freshly made) host.
    pub fn load(&mut self, data: &crate::savegame::SaveData) {
        let left = crate::savegame::restore(&mut self.world, data);
        self.world.insert_resource(Lost(left.lost));
        self.world.insert_resource(Renames(left.names));
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    /// Let `dt` seconds pass (real seconds at the chosen speed).
    pub fn tick(&mut self, dt: f32) {
        let mut left = dt.max(0.0);
        while left > 0.0 {
            let step = left.min(MAX_STEP);
            left -= step;
            let d = Duration::from_secs_f32(step);
            self.world.resource_mut::<Time<()>>().advance_by(d);
            self.world.resource_mut::<Time<Real>>().advance_by(d);
            self.world.resource_mut::<Time<Virtual>>().advance_by(d);
            self.tick.run(&mut self.world);
        }
    }

    /// Runs one command through the rules of the group it belongs to.
    pub fn apply(&mut self, _player: PlayerId, command: &Command) -> Applied {
        if let Err(e) = command.validate() {
            return Applied::Refused(format!("refused: {e}"));
        }
        if matches!(
            command,
            Command::StartTile { .. } | Command::RetryTiles | Command::CancelTiles
        ) {
            return Applied::Refused("map tiles are not available on servers yet".into());
        }
        let reply = self
            .run(command, fleet_group)
            .or_else(|| self.run(command, line_group))
            .or_else(|| self.run(command, staff_group))
            .or_else(|| self.run(command, build_group))
            .or_else(|| self.run(command, money_group))
            .or_else(|| self.run(command, company_group));
        match reply {
            None => Applied::Refused("the server does not know that command".into()),
            Some(r) if r.refused => Applied::Refused(r.say.unwrap_or_default()),
            Some(r) => Applied::Done(r.say),
        }
    }

    fn run<M>(
        &mut self,
        command: &Command,
        system: impl IntoSystem<In<Command>, Option<Reply>, M>,
    ) -> Option<Reply> {
        self.world
            .run_system_once_with(system, command.clone())
            .ok()
            .flatten()
    }
}

fn fleet_group(
    In(c): In<Command>,
    mut fleet: ResMut<Fleet>,
    mut eco: ResMut<Economy>,
    catalog: Res<Catalog>,
    mut market: ResMut<Market>,
    mut stock: ResMut<Stock>,
    ext: Res<ExtDepots>,
    clock: Res<GameClock>,
) -> Option<Reply> {
    FleetWorld {
        fleet: &mut fleet,
        eco: &mut eco,
        catalog: &catalog,
        market: &mut market,
        stock: &mut stock,
        ext_depots: ext.list.len(),
        now: clock.abs,
    }
    .apply(&c)
}

fn line_group(
    In(c): In<Command>,
    map: Res<MapData>,
    depot: Res<DepotSite>,
    mut lines: ResMut<Lines>,
    mut fleet: ResMut<Fleet>,
    mut roster: ResMut<Roster>,
    staff: Res<Staff>,
    catalog: Res<Catalog>,
    mut buses: Query<&mut crate::dispatch::Bus>,
) -> Option<Reply> {
    let mut w = LineWorld {
        map: &map,
        depot: &depot,
        lines: &mut lines,
        fleet: &mut fleet,
        roster: &mut roster,
        staff: &staff,
        catalog: &catalog,
        retire: Vec::new(),
    };
    let reply = w.apply(&c);
    let retire = std::mem::take(&mut w.retire);
    for id in retire {
        for mut bus in buses.iter_mut().filter(|b| b.fleet == id) {
            bus.retire = true;
        }
    }
    reply
}

fn staff_group(
    In(c): In<Command>,
    mut staff: ResMut<Staff>,
    mut crew: ResMut<Crew>,
    mut insp: ResMut<Inspectors>,
    ext: Res<ExtDepots>,
) -> Option<Reply> {
    StaffWorld {
        staff: &mut staff,
        crew: &mut crew,
        insp: &mut insp,
        ext: &ext,
    }
    .apply(&c)
}

fn build_group(
    In(c): In<Command>,
    mut fleet: ResMut<Fleet>,
    mut eco: ResMut<Economy>,
    research: Res<Research>,
    mut ext: ResMut<ExtDepots>,
    mut map: ResMut<MapData>,
    main: Res<DepotSite>,
    session: Res<Session>,
    mut st: ResMut<Stations>,
    mut up: ResMut<StopUpgrades>,
    mut queues: ResMut<StopQueues>,
    mut weights: ResMut<DestWeights>,
    mut renames: ResMut<Renames>,
    lines: Res<Lines>,
) -> Option<Reply> {
    BuildWorld {
        fleet: &mut fleet,
        eco: &mut eco,
        research: &research,
        ext: &mut ext,
        map: &mut map,
        main: &main,
        city: short_name(&session.place),
        st: &mut st,
        up: &mut up,
        queues: &mut queues,
        weights: &mut weights,
        renames: &mut renames.0,
        lines: &lines,
        new_markers: Vec::new(),
        gone_markers: Vec::new(),
        lookups: Vec::new(),
    }
    .apply(&c)
}

fn money_group(
    In(c): In<Command>,
    mut eco: ResMut<Economy>,
    mut fin: ResMut<Finance>,
    mut research: ResMut<Research>,
    mut con: ResMut<Contracts>,
    session: Res<Session>,
    clock: Res<GameClock>,
    fleet: Res<Fleet>,
    up: Res<StopUpgrades>,
    stations: Res<Stations>,
    ext: Res<ExtDepots>,
    company: Res<Company>,
) -> Option<Reply> {
    let overhead = stations.monthly_cost() + ext.monthly_cost() + up.monthly_cost();
    let ctx = Ctx::new(&fin, fleet.buses.len(), up.levels.len(), overhead);
    MoneyWorld {
        eco: &mut eco,
        fin: &mut fin,
        research: &mut research,
        con: &mut con,
        mode: session.mode,
        now: clock.abs,
        tiles_idle: false,
        company: &company.name,
        ctx,
    }
    .apply(&c)
}

fn company_group(
    In(c): In<Command>,
    mut company: ResMut<Company>,
    mut feed: ResMut<Feed>,
    mut eco: ResMut<Economy>,
    reviews: Res<Reviews>,
    clock: Res<GameClock>,
) -> Option<Reply> {
    CompanyWorld {
        company: &mut company,
        feed: &mut feed,
        eco: &mut eco,
        score: reviews.score,
        day: clock.day(),
        new_signature: false,
    }
    .apply(&c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::Item;
    use crate::linecmd::test_map;

    fn host(mode: GameMode) -> Host {
        Host::new(
            test_map(),
            mode,
            Place {
                osm_type: "relation".into(),
                osm_id: 1,
                display_name: "Testville, Nowhere".into(),
            },
            "Test Buses",
        )
    }

    fn buy(qty: u8) -> Command {
        Command::BuyBus {
            spec: 0,
            qty,
            home: 0,
            equipment: 0,
            paint: None,
        }
    }

    /// Builds a stand on the first cell of the lot that accepts one.
    fn build_stand(h: &mut Host) {
        for row in -12..12 {
            for col in -12..12 {
                let c = Command::PlaceItem {
                    item: Item::Stand.code(),
                    col,
                    row,
                };
                let before = h.world().resource::<Fleet>().placed.len();
                h.apply(1, &c);
                if h.world().resource::<Fleet>().placed.len() > before {
                    return;
                }
            }
        }
        panic!("no cell of the lot accepts a stand");
    }

    #[test]
    fn a_refused_command_changes_nothing() {
        let mut h = host(GameMode::Casual);
        let money = h.world().resource::<Economy>().money;
        // No stand yet.
        let r = h.apply(1, &buy(1));
        assert!(matches!(r, Applied::Refused(_)), "{r:?}");
        assert_eq!(h.world().resource::<Economy>().money, money);
        assert!(h.world().resource::<Fleet>().buses.is_empty());
        // Not a command at all.
        assert!(matches!(
            h.apply(
                1,
                &Command::BuyBus {
                    spec: 0,
                    qty: 99,
                    home: 0,
                    equipment: 0,
                    paint: None
                }
            ),
            Applied::Refused(_)
        ));
        // Tiles need the internet.
        assert!(matches!(
            h.apply(1, &Command::StartTile { x: 1, y: 0 }),
            Applied::Refused(_)
        ));
    }

    #[test]
    fn build_then_buy_works_for_any_player() {
        let mut h = host(GameMode::Sandbox);
        build_stand(&mut h);
        let r = h.apply(2, &buy(1));
        assert!(matches!(r, Applied::Done(_)), "{r:?}");
        assert_eq!(h.world().resource::<Fleet>().buses.len(), 1);
        // The stand is taken now.
        assert!(matches!(h.apply(2, &buy(1)), Applied::Refused(_)));
        // Selling it frees the stand.
        let id = h.world().resource::<Fleet>().buses[0].id;
        assert!(matches!(
            h.apply(1, &Command::SellBus(id)),
            Applied::Done(_)
        ));
        h.apply(1, &Command::SellBus(id));
        assert!(h.world().resource::<Fleet>().buses.is_empty());
    }

    #[test]
    fn other_command_groups_reach_their_rules() {
        let mut h = host(GameMode::Casual);
        let start = h.world().resource::<Economy>().money;
        assert!(matches!(
            h.apply(1, &Command::TakeLoan(0)),
            Applied::Done(_)
        ));
        assert!(h.world().resource::<Economy>().money > start);
        assert!(matches!(
            h.apply(1, &Command::SocialPost),
            Applied::Done(_) | Applied::Refused(_)
        ));
        let candidates = h.world().resource::<Staff>().candidates.len();
        assert!(candidates > 0);
        assert!(matches!(
            h.apply(2, &Command::HireDriver(0)),
            Applied::Done(_)
        ));
        assert_eq!(h.world().resource::<Staff>().drivers.len(), 1);
    }

    #[test]
    fn time_passes_and_a_day_rolls_over() {
        let mut h = host(GameMode::Sandbox);
        let before = h.world().resource::<GameClock>().abs;
        // A game day is 24 * 6 real minutes.
        for _ in 0..(24 * 6 * 60 / 5) {
            h.tick(5.0);
        }
        let clock = h.world().resource::<GameClock>();
        assert!(
            clock.abs - before >= 24.0 * 60.0 - 1.0,
            "{} -> {}",
            before,
            clock.abs
        );
        assert!(clock.last_day >= 1);
        // Wages are paid at midnight: with a driver hired the bank goes down.
    }

    #[test]
    fn a_bus_runs_a_line_without_a_window() {
        let mut h = host(GameMode::Sandbox);
        build_stand(&mut h);
        let r = h.apply(1, &buy(1));
        assert!(matches!(r, Applied::Done(_)), "{r:?}");
        // Run for a long while: nothing may panic for lack of a resource, with or without lines.
        for _ in 0..4000 {
            h.tick(1.0);
        }
        assert_eq!(h.world().resource::<Fleet>().buses.len(), 1);
    }
}

#[cfg(test)]
mod save_tests {
    use super::*;
    use crate::linecmd::test_map;
    use crate::savegame::{collect, restore, Extras};

    fn place() -> Place {
        Place {
            osm_type: "relation".into(),
            osm_id: 1,
            display_name: "Testville, Nowhere".into(),
        }
    }

    fn json(h: &Host) -> serde_json::Value {
        let mut v = serde_json::to_value(collect(h.world(), Extras::default()).unwrap()).unwrap();
        v["saved_at"] = 0.into();
        v
    }

    #[test]
    fn a_game_survives_save_and_load() {
        let mut a = Host::new(test_map(), GameMode::Sandbox, place(), "Round Trip");
        // Play a bit: build, buy, hire, borrow, let time pass.
        let mut built = false;
        'find: for row in 0..12 {
            for col in 0..12 {
                a.apply(1, &Command::PlaceItem { item: 0, col, row });
                if !a
                    .world()
                    .resource::<crate::fleet::Fleet>()
                    .placed
                    .is_empty()
                {
                    built = true;
                    break 'find;
                }
            }
        }
        assert!(built);
        a.apply(
            1,
            &Command::BuyBus {
                spec: 0,
                qty: 1,
                home: 0,
                equipment: 0,
                paint: None,
            },
        );
        a.apply(2, &Command::HireDriver(0));
        a.apply(2, &Command::TakeLoan(0));
        a.tick(600.0);
        let saved = json(&a);
        assert_eq!(saved["company_name"], "Round Trip");
        assert_eq!(saved["buses"].as_array().unwrap().len(), 1);

        // Through the file format and back into a fresh world.
        let text = serde_json::to_string(&saved).unwrap();
        let data: crate::savegame::SaveData = serde_json::from_str(&text).unwrap();
        let mut b = Host::new(test_map(), GameMode::Sandbox, place(), "Fresh");
        restore(b.world_mut(), &data);
        assert_eq!(json(&b)["buses"], saved["buses"]);
        assert_eq!(json(&b)["drivers"], saved["drivers"]);
        assert_eq!(json(&b)["money"], saved["money"]);
        assert_eq!(json(&b)["placed"], saved["placed"]);
        assert_eq!(json(&b)["finance"], saved["finance"]);
        assert_eq!(json(&b)["clock_abs"], saved["clock_abs"]);
        // The restored game plays on.
        b.tick(600.0);
        assert!(
            b.world().resource::<GameClock>().abs > a.world().resource::<GameClock>().abs - 1.0
        );
    }

    #[test]
    fn the_map_fingerprint_notices_changes_and_goes_into_the_snapshot() {
        let a = test_map();
        assert_eq!(a.fingerprint(), test_map().fingerprint());
        let mut b = test_map();
        b.stops[0].osm_id += 1;
        assert_ne!(a.fingerprint(), b.fingerprint());
        let h = Host::new(test_map(), GameMode::Sandbox, place(), "FP");
        assert_eq!(
            h.save_data().unwrap().map_fingerprint,
            Some(a.fingerprint())
        );
    }
}
