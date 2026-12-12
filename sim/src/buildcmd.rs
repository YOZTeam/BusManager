//! Depot and map commands (group 4 of the command layer, see `commands`): building and demolishing
//! on the depot lot, expanding the lot, external depots, the company's own stations and the stop
//! card (upgrade, rename, demolish).
//!
//! Map markers are sprites, not game state: the rules only say which markers must appear
//! (`new_markers`) or go away (`gone_markers`), and the system that runs the command does it.

use crate::core::{DestWeights, Economy, StopQueues};
use crate::extdepot::{self, ExtDepot, ExtDepots};
use crate::fleet::anchor;
use crate::fleet::{Fleet, Item, LOT_EXPAND_COST};
use crate::lines::Lines;
use crate::ops::DepotSite;
use crate::osm::MapData;
use crate::reply::{After, Reply};
use crate::research::Research;
use crate::stations::{self, OwnStation, Stations};
use crate::stopup::{self, StopUpgrades};
use crate::util::fmt_money;
use bevy_math::Vec2;
use busmanager_proto::Command;
use std::collections::{HashMap, HashSet};

/// How far from the given point a road node may be (the client already snapped to a node).
pub const SNAP: f32 = 2.0;

/// Everything a depot or map command may read or change.
pub struct BuildWorld<'a> {
    pub fleet: &'a mut Fleet,
    pub eco: &'a mut Economy,
    pub research: &'a Research,
    pub ext: &'a mut ExtDepots,
    pub map: &'a mut MapData,
    pub main: &'a DepotSite,
    /// Short name of the city the game started in (names new depots).
    pub city: &'a str,
    pub st: &'a mut Stations,
    pub up: &'a mut StopUpgrades,
    pub queues: &'a mut StopQueues,
    pub weights: &'a mut DestWeights,
    pub renames: &'a mut HashMap<usize, String>,
    pub lines: &'a Lines,
    /// Outputs: map markers to add (stop index, position) and to remove, and external depots whose
    /// city name must be looked up on the internet.
    pub new_markers: Vec<(usize, Vec2)>,
    pub gone_markers: Vec<usize>,
    pub lookups: Vec<usize>,
}

impl BuildWorld<'_> {
    /// Runs one command. `None` = not a depot or map command.
    pub fn apply(&mut self, command: &Command) -> Option<Reply> {
        Some(match command {
            Command::PlaceItem { item, col, row } => self.place(*item, *col, *row),
            Command::Demolish { col, row } => self.demolish(*col, *row),
            Command::ExpandLot => self.expand_lot(),
            Command::BuildExtDepot { x, y } => self.build_ext(Vec2::new(*x, *y)),
            Command::AddExtStands(k) => self.ext_stands(*k as usize),
            Command::RenameExtDepot { depot, name } => self.rename_ext(*depot as usize, name),
            Command::BuildStation { x, y } => self.build_station(Vec2::new(*x, *y)),
            Command::UpgradeStop(i) => self.upgrade_stop(*i as usize),
            Command::UpgradeAllStops => self.upgrade_all(),
            Command::RenameStop { stop, name } => self.rename_stop(*stop as usize, name),
            Command::DemolishStop(i) => self.demolish_stop(*i as usize),
            _ => return None,
        })
    }

    // --- The depot lot -------------------------------------------------------------------------

    pub fn place(&mut self, code: u8, col: i32, row: i32) -> Reply {
        let Some(item) = Item::from_code(code) else {
            return Reply::silent();
        };
        let price = item.price();
        // The client sends the cell under the cursor; the item is centred on it.
        let (c, r) = anchor(item, (col, row));
        if let Err(why) = self.fleet.can_place(item, c, r) {
            return Reply::refuse(why);
        }
        if self.eco.money < price {
            return Reply::refuse(format!(
                "Not enough money: {} costs {}",
                item.label(),
                fmt_money(price)
            ));
        }
        if self.fleet.place(item, c, r) {
            self.eco.money -= price;
            self.eco.costs += price;
            if item != Item::Stand {
                return Reply::say(format!("{} built", item.label()));
            }
        }
        Reply::silent()
    }

    pub fn demolish(&mut self, col: i32, row: i32) -> Reply {
        match self.fleet.remove_at((col, row)) {
            Ok(p) => {
                let refund = p.item.price() * 0.5;
                self.eco.money += refund;
                Reply::say(format!(
                    "{} removed, refunded {}",
                    p.item.label(),
                    fmt_money(refund)
                ))
            }
            Err(why) => Reply::refuse(why),
        }
    }

    pub fn expand_lot(&mut self) -> Reply {
        let lvl = self.fleet.lot_level as usize;
        if lvl >= 2 {
            return Reply::silent();
        }
        let cost = LOT_EXPAND_COST[lvl];
        if !self.research.lot_unlocked(lvl) {
            Reply::refuse("Research the lot expansion first (flask button)")
        } else if self.eco.money < cost {
            Reply::refuse(format!(
                "Not enough money: expanding costs {}",
                fmt_money(cost)
            ))
        } else {
            self.eco.money -= cost;
            self.eco.costs += cost;
            self.fleet.lot_level += 1;
            self.fleet.version += 1;
            Reply::say("The lot has been expanded")
        }
    }

    // --- External depots -----------------------------------------------------------------------

    pub fn build_ext(&mut self, at: Vec2) -> Reply {
        if !self.research.done[extdepot::TECH] {
            return Reply::refuse("Research \"External depots\" first");
        }
        if self.ext.list.len() >= extdepot::MAX_DEPOTS {
            return Reply::refuse(format!(
                "You can have {} external depots",
                extdepot::MAX_DEPOTS
            ));
        }
        let Some((node, pos)) = extdepot::spot(self.map, self.main, self.ext, at, SNAP) else {
            return Reply::refuse("Pick a free spot on a road (not too close to another depot)");
        };
        if self.eco.money < extdepot::BUILD_COST {
            return Reply::refuse(format!(
                "A new depot costs {}",
                fmt_money(extdepot::BUILD_COST)
            ));
        }
        self.eco.money -= extdepot::BUILD_COST;
        self.eco.costs += extdepot::BUILD_COST;
        let k = self.ext.list.len();
        self.ext.list.push(ExtDepot {
            name: extdepot::auto_name(self.city),
            auto: true,
            pos,
            node,
            stands: extdepot::BLOCK,
        });
        self.fleet.ext_stands = self.ext.stands();
        self.fleet.version += 1;
        self.ext.version += 1;
        // The name of the nearest city comes from OpenStreetMap a moment later.
        self.lookups.push(k);
        Reply {
            refused: false,
            say: Some(format!("Built {}", self.ext.list[k].name)),
            after: Some(After::ExtBuilt),
        }
    }

    pub fn ext_stands(&mut self, k: usize) -> Reply {
        let Some(d) = self.ext.list.get(k) else {
            return Reply::silent();
        };
        if d.stands >= extdepot::MAX_STANDS {
            return Reply::silent();
        }
        if self.eco.money < extdepot::BLOCK_COST {
            return Reply::refuse(format!(
                "{} stands cost {}",
                extdepot::BLOCK,
                fmt_money(extdepot::BLOCK_COST)
            ));
        }
        self.eco.money -= extdepot::BLOCK_COST;
        self.eco.costs += extdepot::BLOCK_COST;
        self.ext.list[k].stands += extdepot::BLOCK;
        self.fleet.ext_stands = self.ext.stands();
        self.fleet.version += 1;
        self.ext.version += 1;
        Reply::silent()
    }

    pub fn rename_ext(&mut self, k: usize, name: &str) -> Reply {
        let typed = name.trim().to_string();
        let city = self.city.to_string();
        let Some(d) = self.ext.list.get_mut(k) else {
            return Reply::silent();
        };
        if typed.is_empty() {
            d.auto = true;
            d.name = extdepot::auto_name(&city);
            self.lookups.push(k);
        } else {
            d.auto = false;
            d.name = typed;
        }
        self.ext.version += 1;
        Reply {
            refused: false,
            say: None,
            after: Some(After::ExtRenamed),
        }
    }

    // --- Stations and stops --------------------------------------------------------------------

    pub fn build_station(&mut self, at: Vec2) -> Reply {
        let Some((_, npos)) = self.map.nearest_node(at, SNAP) else {
            return Reply::refuse("Click on a road");
        };
        if !stations::is_free(self.map, npos) {
            return Reply::refuse("Too close to another stop");
        }
        if self.eco.money < stations::BUILD_COST {
            return Reply::refuse(format!(
                "Not enough money: a station costs {}",
                fmt_money(stations::BUILD_COST)
            ));
        }
        let name = format!("My station {}", self.st.own.len() + 1);
        let Some(i) =
            stations::add_station(self.map, self.queues, self.weights, npos, name.clone())
        else {
            return Reply::silent();
        };
        self.eco.money -= stations::BUILD_COST;
        self.eco.costs += stations::BUILD_COST;
        self.st.own.push(OwnStation {
            pos: npos,
            name: name.clone(),
            stop: i,
            gone: false,
        });
        self.new_markers.push((i, npos));
        Reply {
            refused: false,
            say: Some(format!("Built {name} and added it to the line")),
            after: Some(After::StationBuilt(i)),
        }
    }

    pub fn live_stop(&self, i: usize) -> bool {
        self.map.stops.get(i).is_some_and(|s| !s.removed())
    }

    pub fn upgrade_stop(&mut self, i: usize) -> Reply {
        if !self.live_stop(i) {
            return Reply::silent();
        }
        let name = self.map.stops[i].name.clone();
        Reply::say(stopup::buy_next(self.up, self.eco, i, &name))
    }

    pub fn upgrade_all(&mut self) -> Reply {
        let mut used: Vec<usize> = self
            .lines
            .0
            .iter()
            .flat_map(|l| l.route.stop_at.iter().flatten().copied())
            .collect();
        used.sort_unstable();
        used.dedup();
        // Level by level over all stops (so the money is spread evenly), up to the top.
        let (mut n, mut spent) = (0, 0.0);
        let mut touched = HashSet::new();
        'levels: for pass in 0..stopup::LEVELS.len() {
            for &i in &used {
                if self.up.level(i) as usize != pass || !self.live_stop(i) {
                    continue;
                }
                let price = stopup::LEVELS[pass].1;
                if self.eco.money < price {
                    break 'levels;
                }
                let before = self.eco.money;
                let name = self.map.stops[i].name.clone();
                stopup::buy_next(self.up, self.eco, i, &name);
                spent += before - self.eco.money;
                touched.insert(i);
                n += 1;
            }
        }
        Reply::say(if n == 0 {
            "No stop on your lines can be upgraded (or not enough money)".to_string()
        } else {
            format!(
                "Upgraded {} stops ({n} upgrades) for {}",
                touched.len(),
                fmt_money(spent)
            )
        })
    }

    pub fn rename_stop(&mut self, i: usize, name: &str) -> Reply {
        let name = name.trim().to_string();
        if name.is_empty() || i >= self.map.stops.len() {
            return Reply::silent();
        }
        self.map.stops[i].name = name.clone();
        self.renames.insert(i, name);
        Reply {
            refused: false,
            say: Some("Stop renamed".into()),
            after: Some(After::StopRenamed),
        }
    }

    pub fn demolish_stop(&mut self, i: usize) -> Reply {
        let Some(k) = self.st.own.iter().position(|o| o.stop == i && !o.gone) else {
            return Reply::refuse("Only stations you built can be demolished");
        };
        if let Some(line) = self
            .lines
            .0
            .iter()
            .find(|l| l.route.stop_at.iter().flatten().any(|&s| s == i))
        {
            return Reply::refuse(format!(
                "{} is used by {}: remove the line first",
                self.st.own[k].name, line.name
            ));
        }
        stations::tombstone(self.map, self.queues, self.weights, i);
        self.gone_markers.push(i);
        let back = stations::refund(self.up.level(i));
        self.eco.money += back;
        self.up.levels.remove(&i);
        self.st.own[k].gone = true;
        Reply {
            refused: false,
            say: Some(format!(
                "Demolished {}, refunded {} (no more upkeep)",
                self.st.own[k].name,
                fmt_money(back)
            )),
            after: Some(After::StopDemolished),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::Room;
    use crate::linecmd::{test_depot, test_map, LineWorld};
    use crate::ops::Staff;
    use crate::roster::Roster;
    use busmanager_proto::Waypoint;

    struct Rig {
        fleet: Fleet,
        eco: Economy,
        research: Research,
        ext: ExtDepots,
        map: MapData,
        main: DepotSite,
        st: Stations,
        up: StopUpgrades,
        queues: StopQueues,
        weights: DestWeights,
        renames: HashMap<usize, String>,
        lines: Lines,
        markers: (Vec<(usize, Vec2)>, Vec<usize>, Vec<usize>),
    }

    impl Rig {
        fn new() -> Self {
            let map = test_map();
            let main = test_depot(&map);
            let queues = StopQueues::new(&map.stops);
            let weights = DestWeights(
                crate::demand::build(&map.stops)
                    .into_iter()
                    .map(|c| c.weight)
                    .collect(),
            );
            let mut eco = Economy::default();
            eco.money = 1_000_000.0;
            Rig {
                fleet: Fleet::default(),
                eco,
                research: Research::default(),
                ext: ExtDepots::default(),
                map,
                main,
                st: Stations::default(),
                up: StopUpgrades::default(),
                queues,
                weights,
                renames: HashMap::new(),
                lines: Lines::default(),
                markers: Default::default(),
            }
        }

        fn run(&mut self, c: Command) -> Reply {
            let mut w = BuildWorld {
                fleet: &mut self.fleet,
                eco: &mut self.eco,
                research: &self.research,
                ext: &mut self.ext,
                map: &mut self.map,
                main: &self.main,
                city: "Testville",
                st: &mut self.st,
                up: &mut self.up,
                queues: &mut self.queues,
                weights: &mut self.weights,
                renames: &mut self.renames,
                lines: &self.lines,
                new_markers: vec![],
                gone_markers: vec![],
                lookups: vec![],
            };
            let r = w.apply(&c).expect("a depot or map command");
            self.markers = (w.new_markers, w.gone_markers, w.lookups);
            r
        }

        /// A road point that is not near any stop.
        fn free_point(&self) -> Vec2 {
            let g = &self.map.graph;
            g.node_indices()
                .map(|n| g[n])
                .find(|p| self.map.stops.iter().all(|s| s.pos.distance(*p) > 45.0))
                .expect("a free road point")
        }
    }

    #[test]
    fn items_are_built_and_demolished_for_half_the_price() {
        let mut r = Rig::new();
        let item = Item::Room(Room::Workshop);
        let price = item.price();
        let before = r.eco.money;
        let reply = r.run(Command::PlaceItem {
            item: item.code(),
            col: 10,
            row: 10,
        });
        assert!(reply.say.unwrap().ends_with("built"), "built");
        assert!((before - r.eco.money - price).abs() < 0.01);
        assert!(r.fleet.has_room(Room::Workshop));
        // Demolishing any cell of the building gives half back.
        let money = r.eco.money;
        let reply = r.run(Command::Demolish { col: 10, row: 10 });
        assert!(reply.say.unwrap().contains("refunded"));
        assert!((r.eco.money - money - price * 0.5).abs() < 0.01);
        assert!(!r.fleet.has_room(Room::Workshop));
        // Nothing there any more.
        assert!(r.run(Command::Demolish { col: 10, row: 10 }).say.is_some());
    }

    #[test]
    fn building_needs_money_and_a_free_place() {
        let mut r = Rig::new();
        let code = Item::Room(Room::Workshop).code();
        r.eco.money = 1.0;
        let reply = r.run(Command::PlaceItem {
            item: code,
            col: 10,
            row: 10,
        });
        assert!(reply.say.unwrap().contains("Not enough money"));
        assert!(!r.fleet.has_room(Room::Workshop));
        r.eco.money = 1_000_000.0;
        r.run(Command::PlaceItem {
            item: code,
            col: 10,
            row: 10,
        });
        let money = r.eco.money;
        // The same place again is refused and costs nothing.
        let reply = r.run(Command::PlaceItem {
            item: code,
            col: 10,
            row: 10,
        });
        assert!(reply.say.is_some());
        assert_eq!(r.eco.money, money);
        // An item code that does not exist is ignored.
        assert_eq!(
            r.run(Command::PlaceItem {
                item: 60,
                col: 0,
                row: 0
            }),
            Reply::default()
        );
    }

    #[test]
    fn the_lot_grows_only_after_research() {
        let mut r = Rig::new();
        r.research.done[0] = false;
        assert!(r
            .run(Command::ExpandLot)
            .say
            .unwrap()
            .contains("Research the lot"));
        assert_eq!(r.fleet.lot_level, 0);
        r.research.done[0] = true;
        let money = r.eco.money;
        assert_eq!(
            r.run(Command::ExpandLot).say.as_deref(),
            Some("The lot has been expanded")
        );
        assert_eq!(r.fleet.lot_level, 1);
        assert!((money - r.eco.money - LOT_EXPAND_COST[0]).abs() < 0.01);
    }

    #[test]
    fn external_depots_follow_the_rules() {
        let mut r = Rig::new();
        let at = r.map.graph[r.map.graph.node_indices().nth(6).unwrap()];
        let build = |r: &mut Rig| r.run(Command::BuildExtDepot { x: at.x, y: at.y });
        r.research.done[extdepot::TECH] = false;
        assert!(build(&mut r).say.unwrap().contains("Research"));
        r.research.done[extdepot::TECH] = true;
        let money = r.eco.money;
        let reply = build(&mut r);
        assert_eq!(reply.after, Some(After::ExtBuilt));
        assert_eq!(r.ext.list.len(), 1);
        assert_eq!(r.ext.list[0].name, "Testville Depot");
        assert!((money - r.eco.money - extdepot::BUILD_COST).abs() < 0.01);
        // The city name is looked up afterwards.
        assert_eq!(r.markers.2, vec![0]);
        assert_eq!(r.fleet.ext_stands, vec![extdepot::BLOCK]);
        // Not twice on the same spot, and not on a point that is no road.
        assert!(build(&mut r).say.unwrap().contains("free spot"));
        let reply = r.run(Command::BuildExtDepot {
            x: 5000.0,
            y: 5000.0,
        });
        assert!(reply.say.unwrap().contains("free spot"));
        assert_eq!(r.ext.list.len(), 1);
        // More stands, until the top.
        r.run(Command::AddExtStands(0));
        assert_eq!(r.ext.list[0].stands, 2 * extdepot::BLOCK);
        assert_eq!(r.run(Command::AddExtStands(7)), Reply::default());
        r.eco.money = 1.0;
        assert!(r.run(Command::AddExtStands(0)).say.is_some());
        assert_eq!(r.ext.list[0].stands, 2 * extdepot::BLOCK);
    }

    #[test]
    fn depot_names_can_be_set_and_reset() {
        let mut r = Rig::new();
        r.research.done[extdepot::TECH] = true;
        let at = r.map.graph[r.map.graph.node_indices().nth(6).unwrap()];
        r.run(Command::BuildExtDepot { x: at.x, y: at.y });
        let reply = r.run(Command::RenameExtDepot {
            depot: 0,
            name: "  North yard ".into(),
        });
        assert_eq!(reply.after, Some(After::ExtRenamed));
        assert_eq!(r.ext.list[0].name, "North yard");
        assert!(!r.ext.list[0].auto);
        r.run(Command::RenameExtDepot {
            depot: 0,
            name: String::new(),
        });
        assert!(r.ext.list[0].auto);
        assert_eq!(r.ext.list[0].name, "Testville Depot");
        assert_eq!(r.markers.2, vec![0]);
        assert_eq!(
            r.run(Command::RenameExtDepot {
                depot: 3,
                name: "x".into()
            }),
            Reply::default()
        );
    }

    #[test]
    fn stations_are_built_renamed_and_demolished() {
        let mut r = Rig::new();
        let stops = r.map.stops.len();
        let at = r.free_point();
        let money = r.eco.money;
        let reply = r.run(Command::BuildStation { x: at.x, y: at.y });
        assert_eq!(reply.after, Some(After::StationBuilt(stops)));
        assert_eq!(r.map.stops.len(), stops + 1);
        assert_eq!(r.map.stops[stops].name, "My station 1");
        assert!((money - r.eco.money - stations::BUILD_COST).abs() < 0.01);
        assert_eq!(r.markers.0.len(), 1);
        // Too close to the new stop, or off the road.
        assert!(r
            .run(Command::BuildStation { x: at.x, y: at.y })
            .say
            .unwrap()
            .contains("Too close"));
        assert!(r
            .run(Command::BuildStation { x: 9000.0, y: 0.0 })
            .say
            .unwrap()
            .contains("road"));
        assert_eq!(r.map.stops.len(), stops + 1);
        // Rename.
        let reply = r.run(Command::RenameStop {
            stop: stops as u32,
            name: " Harbour ".into(),
        });
        assert_eq!(reply.after, Some(After::StopRenamed));
        assert_eq!(r.map.stops[stops].name, "Harbour");
        assert_eq!(r.renames.get(&stops).map(String::as_str), Some("Harbour"));
        assert_eq!(
            r.run(Command::RenameStop {
                stop: 999,
                name: "x".into()
            }),
            Reply::default()
        );
        // Upgrade once, then demolish: half of the build price and the upgrade comes back.
        r.run(Command::UpgradeStop(stops as u32));
        assert_eq!(r.up.level(stops), 1);
        let money = r.eco.money;
        let reply = r.run(Command::DemolishStop(stops as u32));
        assert_eq!(reply.after, Some(After::StopDemolished));
        assert!((r.eco.money - money - stations::refund(1)).abs() < 0.01);
        assert_eq!(r.markers.1, vec![stops]);
        assert!(r.map.stops[stops].removed());
        assert_eq!(r.up.level(stops), 0);
        // Only own stations that still stand can be demolished.
        for s in [stops, 0] {
            assert!(r
                .run(Command::DemolishStop(s as u32))
                .say
                .unwrap()
                .contains("Only stations you built"));
        }
        // A demolished stop cannot be upgraded.
        assert_eq!(r.run(Command::UpgradeStop(stops as u32)), Reply::default());
    }

    #[test]
    fn a_station_on_a_line_cannot_be_demolished_and_upgrade_all_reaches_line_stops() {
        let mut r = Rig::new();
        let at = r.free_point();
        r.run(Command::BuildStation { x: at.x, y: at.y });
        let own = r.map.stops.len() - 1;
        // A line through the new station and a real stop.
        let wps = vec![
            Waypoint::Stop {
                index: 0,
                x: r.map.stops[0].pos.x,
                y: r.map.stops[0].pos.y,
            },
            Waypoint::Stop {
                index: own as u32,
                x: r.map.stops[own].pos.x,
                y: r.map.stops[own].pos.y,
            },
        ];
        let mut fleet = Fleet::default();
        let mut roster = Roster::default();
        let staff = Staff::default();
        let catalog = crate::fleet::Catalog(crate::fleet::builtin_specs());
        let reply = LineWorld {
            map: &r.map,
            depot: &r.main,
            lines: &mut r.lines,
            fleet: &mut fleet,
            roster: &mut roster,
            staff: &staff,
            catalog: &catalog,
            retire: vec![],
        }
        .apply(&Command::CreateLine {
            name: None,
            interval: None,
            waypoints: wps,
        })
        .unwrap();
        assert_eq!(reply.after, Some(crate::reply::After::LineCreated));
        let reply = r.run(Command::DemolishStop(own as u32));
        assert!(reply.say.unwrap().contains("remove the line first"));
        assert!(!r.map.stops[own].removed());
        // Upgrade all: every stop on the line goes up level by level as far as the money goes.
        let reply = r.run(Command::UpgradeAllStops);
        assert!(reply.say.unwrap().starts_with("Upgraded 2 stops"));
        assert_eq!(r.up.level(0), stopup::LEVELS.len() as u8);
        assert_eq!(r.up.level(own), stopup::LEVELS.len() as u8);
        // Nothing left to buy.
        assert!(r
            .run(Command::UpgradeAllStops)
            .say
            .unwrap()
            .starts_with("No stop on your lines"));
    }
}
