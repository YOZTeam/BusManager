//! Line, timetable, shift and fare commands (group 2 of the command layer, see `commands`).
//!
//! Like `fleetcmd`, the rules are plain functions on a world struct, so they run (and are tested)
//! without an app. Bus entities driving on the map are not touched here: when a running bus must
//! go home, its fleet id is put in `retire` and the system sets the flag on the entity.

use crate::commands::{After, Reply};
use crate::fleet::{Catalog, Fleet};
use crate::lineedit::{
    estimate, terminus_count, visit_stops, StopRule, MAX_DUE, MAX_TERMINUS_PER_STOP,
};
use crate::ops::{DepotSite, Shift, Staff, Timetable};
use crate::osm::MapData;
use crate::roster::{self, Group, Roster};
use crate::save::SavedWp;
use crate::{build_line, palette, Lines};
use busmanager_proto::{Command, TimeField, Waypoint};
use std::collections::HashSet;

impl From<Waypoint> for SavedWp {
    fn from(w: Waypoint) -> Self {
        match w {
            Waypoint::Stop { index, x, y } => SavedWp::Stop {
                idx: index as usize,
                x,
                y,
            },
            Waypoint::Via { x, y } => SavedWp::Via { x, y },
        }
    }
}

impl From<&SavedWp> for Waypoint {
    fn from(w: &SavedWp) -> Self {
        match *w {
            SavedWp::Stop { idx, x, y } => Waypoint::Stop {
                index: idx as u32,
                x,
                y,
            },
            SavedWp::Via { x, y } => Waypoint::Via { x, y },
        }
    }
}

/// Everything a line command may read or change.
pub struct LineWorld<'a> {
    pub map: &'a MapData,
    pub depot: &'a DepotSite,
    pub lines: &'a mut Lines,
    pub fleet: &'a mut Fleet,
    pub roster: &'a mut Roster,
    pub staff: &'a Staff,
    pub catalog: &'a Catalog,
    /// Fleet ids of running buses that must drive home after their loop.
    pub retire: Vec<u32>,
}

/// Gives a line the first free bus that fits it. `false` = none.
pub fn assign_bus(fleet: &mut Fleet, roster: &Roster, catalog: &Catalog, line_idx: usize) -> bool {
    let Some(id) = fleet.unassigned_where(|b| {
        catalog
            .0
            .get(b.spec)
            .is_none_or(|s| roster::bus_fits_line(roster, s.category, line_idx))
    }) else {
        return false;
    };
    if let Some(b) = fleet.get_mut(id) {
        b.assigned = Some(line_idx);
    }
    fleet.version += 1;
    true
}

impl LineWorld<'_> {
    /// Runs one command. `None` = not a line command.
    pub fn apply(&mut self, command: &Command) -> Option<Reply> {
        Some(match command {
            Command::CreateLine {
                name,
                interval,
                waypoints,
            } => self.create(name.clone(), *interval, waypoints),
            Command::AddLineBus(l) => self.add_bus(*l as usize),
            Command::RemoveLineBus(l) => self.remove_bus(*l as usize),
            Command::ShiftTimetable { line, field, delta } => {
                self.shift_timetable(*line as usize, *field, *delta)
            }
            Command::ShiftStopDue { line, visit, delta } => {
                self.shift_due(*line as usize, *visit as usize, *delta)
            }
            Command::ToggleTerminus { line, visit } => {
                self.toggle_terminus(*line as usize, *visit as usize)
            }
            Command::EstimateDue { line } => {
                if let Some(l) = self.lines.0.get_mut(*line as usize) {
                    let est = estimate(&l.route);
                    for (r, e) in l.rules.iter_mut().zip(est) {
                        r.due = Some(e);
                    }
                }
                Reply::silent()
            }
            Command::ClearStopRules { line } => {
                if let Some(l) = self.lines.0.get_mut(*line as usize) {
                    for r in l.rules.iter_mut() {
                        *r = StopRule::default();
                    }
                }
                Reply::silent()
            }
            Command::ToggleDepotShift { depot, shift } => {
                let m = self.roster.depot_mask(*depot as usize);
                let new = Roster::toggle(m, Shift::ALL[*shift as usize % 3]);
                self.roster.depot_shifts.insert(*depot as usize, new);
                self.roster.version += 1;
                Reply::silent()
            }
            Command::ToggleBusShift { bus, shift } => {
                let m = self.roster.bus_mask(*bus);
                let new = Roster::toggle(m, Shift::ALL[*shift as usize % 3]);
                self.roster.bus_shifts.insert(*bus, new);
                self.roster.version += 1;
                Reply::silent()
            }
            Command::CycleBusDriver(id) => self.cycle_driver(*id),
            Command::SetLineGroup { line, group } => {
                if (*line as usize) < self.lines.0.len() {
                    let g = Group::from_index(*group);
                    if g == Group::All {
                        self.roster.line_group.remove(&(*line as usize));
                    } else {
                        self.roster.line_group.insert(*line as usize, g);
                    }
                    self.roster.version += 1;
                }
                Reply::silent()
            }
            Command::StepFare { line, dir } => {
                if let Some(l) = self.lines.0.get_mut(*line as usize) {
                    l.fare = crate::finance::step_fare(l.fare, *dir);
                }
                Reply::silent()
            }
            Command::StepFareAll { dir } => {
                for l in self.lines.0.iter_mut() {
                    l.fare = crate::finance::step_fare(l.fare, *dir);
                }
                Reply::silent()
            }
            _ => return None,
        })
    }

    fn create(&mut self, name: Option<String>, interval: Option<u32>, wps: &[Waypoint]) -> Reply {
        let recipe: Vec<SavedWp> = wps.iter().copied().map(SavedWp::from).collect();
        let mut items = Vec::new();
        for w in &recipe {
            match crate::save::restore_wp(self.map, w) {
                Some(item) => items.push(item),
                None => return Reply::say("A stop of this line is no longer on the map"),
            }
        }
        let idx = self.lines.0.len();
        let mut timetable = Timetable::default();
        if let Some(iv) = interval {
            timetable.interval = iv.clamp(5, 60);
        }
        let name = name.unwrap_or_else(|| format!("Line {}", idx + 1));
        let Some(line) = build_line(
            self.map,
            self.depot,
            &items,
            name.clone(),
            palette(idx),
            timetable,
            recipe,
        ) else {
            return Reply::say(
                "No road connects these stops (one-way streets or separate road networks)",
            );
        };
        self.lines.0.push(line);
        // Start the line with up to two buses from the depot.
        let mut sent = 0;
        for _ in 0..2 {
            if assign_bus(self.fleet, self.roster, self.catalog, idx) {
                sent += 1;
            }
        }
        let note = if sent == 0 {
            "no free bus: buy one in the Depot, then press “+ Bus”"
        } else {
            "set its timetable with “Timetable” in the Lines panel"
        };
        Reply {
            say: Some(format!(
                "{name} opened with {sent} bus{} · {note}",
                if sent == 1 { "" } else { "es" }
            )),
            after: Some(After::LineCreated),
        }
    }

    fn add_bus(&mut self, i: usize) -> Reply {
        if i < self.lines.0.len() && assign_bus(self.fleet, self.roster, self.catalog, i) {
            Reply::say(format!("Bus assigned to {}", self.lines.0[i].name))
        } else {
            Reply::say("No free bus in the depot: buy or service one in the Depot view")
        }
    }

    fn remove_bus(&mut self, i: usize) -> Reply {
        // Prefer a bus that is waiting in the depot; otherwise the running one goes home after its loop.
        let pick = self
            .fleet
            .buses
            .iter()
            .filter(|b| b.assigned == Some(i))
            .max_by_key(|b| (b.line.is_none() && b.depart.is_none()) as u8)
            .map(|b| (b.id, b.line.is_none() && b.depart.is_none()));
        let Some((id, parked)) = pick else {
            return Reply::silent();
        };
        if let Some(b) = self.fleet.get_mut(id) {
            b.assigned = None;
        }
        self.fleet.version += 1;
        if !parked {
            self.retire.push(id);
        }
        Reply::say(format!(
            "Bus taken off {}",
            self.lines
                .0
                .get(i)
                .map(|l| l.name.as_str())
                .unwrap_or("the line")
        ))
    }

    fn shift_timetable(&mut self, line: usize, field: TimeField, d: i32) -> Reply {
        if let Some(l) = self.lines.0.get_mut(line) {
            let t = &mut l.timetable;
            match field {
                TimeField::First => t.first = (t.first as i32 + d).clamp(0, t.last as i32) as u32,
                TimeField::Last => t.last = (t.last as i32 + d).clamp(t.first as i32, 1439) as u32,
                TimeField::Interval => t.interval = (t.interval as i32 + d).clamp(5, 60) as u32,
            }
        }
        Reply::silent()
    }

    fn shift_due(&mut self, line: usize, k: usize, d: i8) -> Reply {
        let Some(l) = self.lines.0.get_mut(line) else {
            return Reply::silent();
        };
        if k >= l.rules.len() {
            return Reply::silent();
        }
        let base = l.rules[k]
            .due
            .or_else(|| (0..k).rev().find_map(|j| l.rules[j].due))
            .unwrap_or(0) as i32;
        l.rules[k].due = Some((base + d as i32).clamp(0, MAX_DUE as i32) as u16);
        Reply::silent()
    }

    fn toggle_terminus(&mut self, line: usize, k: usize) -> Reply {
        let Some(l) = self.lines.0.get_mut(line) else {
            return Reply::silent();
        };
        let n = l.rules.len();
        if k == 0 || k + 1 >= n {
            return Reply::silent();
        }
        if l.rules[k].terminus {
            l.rules[k].terminus = false;
        } else {
            let stop = visit_stops(&l.route)[k];
            if terminus_count(&l.route, &l.rules, stop) >= MAX_TERMINUS_PER_STOP {
                return Reply::say(format!(
                    "A stop can be a terminus at most {MAX_TERMINUS_PER_STOP} times"
                ));
            }
            l.rules[k].terminus = true;
            if l.rules[k].due.is_none() {
                l.rules[k].due = estimate(&l.route).get(k).copied();
            }
        }
        Reply::silent()
    }

    fn cycle_driver(&mut self, id: u32) -> Reply {
        let r = &mut *self.roster;
        // Auto -> each driver that is not fixed to another bus -> Auto
        let taken: HashSet<u32> = r
            .bus_driver
            .iter()
            .filter(|(b, _)| **b != id)
            .map(|(_, d)| *d)
            .collect();
        let options: Vec<u32> = self
            .staff
            .drivers
            .iter()
            .map(|d| d.id)
            .filter(|d| !taken.contains(d))
            .collect();
        let next = match r.bus_driver.get(&id) {
            None => options.first().copied(),
            Some(cur) => options
                .iter()
                .position(|d| d == cur)
                .and_then(|i| options.get(i + 1))
                .copied(),
        };
        match next {
            Some(d) => {
                r.bus_driver.insert(id, d);
            }
            None => {
                r.bus_driver.remove(&id);
            }
        }
        r.version += 1;
        Reply::silent()
    }
}

#[cfg(test)]
/// A straight road with four bus stops, loaded through the real Overpass reader.
pub(crate) fn test_map() -> MapData {
    let mut els = String::new();
    let mut nodes = Vec::new();
    for i in 0..8 {
        els.push_str(&format!(
            r#"{{"type":"node","id":{},"lat":33.0,"lon":{}}},"#,
            i + 1,
            -7.0 + i as f64 * 0.001
        ));
        nodes.push((i + 1).to_string());
    }
    for (k, at) in [0, 2, 4, 6].iter().enumerate() {
        els.push_str(&format!(
                r#"{{"type":"node","id":{},"lat":33.00005,"lon":{},"tags":{{"highway":"bus_stop","name":"S{k}"}}}},"#,
                100 + k,
                -7.0 + *at as f64 * 0.001
            ));
    }
    els.push_str(&format!(
        r#"{{"type":"way","id":50,"nodes":[{}],"tags":{{"highway":"residential"}}}}"#,
        nodes.join(",")
    ));
    let json = format!(r#"{{"elements":[{els}]}}"#);
    crate::osm::load_overpass(json.as_bytes()).expect("map")
}

#[cfg(test)]
pub(crate) fn test_depot(map: &MapData) -> DepotSite {
    DepotSite {
        node: map.stops[0].node,
        pos: map.stops[0].pos,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::{builtin_specs, Item};
    use crate::ops::Driver;
    use busmanager_proto::Waypoint;

    struct Rig {
        map: MapData,
        depot: DepotSite,
        lines: Lines,
        fleet: Fleet,
        roster: Roster,
        staff: Staff,
        catalog: Catalog,
    }

    impl Rig {
        fn new() -> Self {
            let map = test_map();
            assert!(map.stops.len() >= 3, "stops: {}", map.stops.len());
            let depot = test_depot(&map);
            Rig {
                map,
                depot,
                lines: Lines::default(),
                fleet: Fleet::default(),
                roster: Roster::default(),
                staff: Staff::default(),
                catalog: Catalog(builtin_specs()),
            }
        }

        fn run(&mut self, c: Command) -> (Reply, Vec<u32>) {
            let mut w = LineWorld {
                map: &self.map,
                depot: &self.depot,
                lines: &mut self.lines,
                fleet: &mut self.fleet,
                roster: &mut self.roster,
                staff: &self.staff,
                catalog: &self.catalog,
                retire: Vec::new(),
            };
            let r = w.apply(&c).expect("a line command");
            (r, w.retire)
        }

        fn stops(&self, n: usize) -> Vec<Waypoint> {
            self.map
                .stops
                .iter()
                .take(n)
                .enumerate()
                .map(|(i, s)| Waypoint::Stop {
                    index: i as u32,
                    x: s.pos.x,
                    y: s.pos.y,
                })
                .collect()
        }

        fn line(&mut self, name: Option<&str>) -> Reply {
            let wps = self.stops(3);
            self.run(Command::CreateLine {
                name: name.map(str::to_string),
                interval: Some(12),
                waypoints: wps,
            })
            .0
        }
    }

    #[test]
    fn a_line_is_built_from_waypoints() {
        let mut r = Rig::new();
        let reply = r.line(Some("Express"));
        assert_eq!(reply.after, Some(After::LineCreated), "{:?}", reply.say);
        assert_eq!(r.lines.0.len(), 1);
        let l = &r.lines.0[0];
        assert_eq!(l.name, "Express");
        assert_eq!(l.timetable.interval, 12);
        assert_eq!(l.recipe.len(), 3);
        // No bus in the depot yet.
        assert!(reply.say.unwrap().contains("no free bus"));
        // The default name counts lines.
        r.line(None);
        assert_eq!(r.lines.0[1].name, "Line 2");
    }

    #[test]
    fn a_line_with_missing_stops_is_refused() {
        let mut r = Rig::new();
        let reply = r
            .run(Command::CreateLine {
                name: None,
                interval: None,
                waypoints: vec![
                    Waypoint::Stop {
                        index: 900,
                        x: 99999.0,
                        y: 99999.0,
                    },
                    Waypoint::Stop {
                        index: 901,
                        x: -99999.0,
                        y: 99999.0,
                    },
                ],
            })
            .0;
        assert_eq!(reply.after, None);
        assert!(reply.say.unwrap().contains("no longer on the map"));
        assert!(r.lines.0.is_empty());
    }

    #[test]
    fn buses_are_added_and_removed() {
        let mut r = Rig::new();
        for i in 0..3 {
            assert!(r.fleet.place(Item::Stand, 5 + i, 0));
            r.fleet.add_at(0, 0, None, 100.0, 100.0, 100.0);
        }
        r.line(None);
        // Two buses start on the new line, one is left.
        assert_eq!(
            r.fleet
                .buses
                .iter()
                .filter(|b| b.assigned == Some(0))
                .count(),
            2
        );
        let (reply, _) = r.run(Command::AddLineBus(0));
        assert!(reply.say.unwrap().starts_with("Bus assigned"));
        let (reply, _) = r.run(Command::AddLineBus(0));
        assert!(reply.say.unwrap().contains("No free bus"));
        // A parked bus is taken off at once; a running one is told to retire.
        let (reply, retire) = r.run(Command::RemoveLineBus(0));
        assert!(reply.say.unwrap().starts_with("Bus taken off"));
        assert!(retire.is_empty());
        for b in r.fleet.buses.iter_mut().filter(|b| b.assigned == Some(0)) {
            b.line = Some(0);
        }
        let running: Vec<u32> = r
            .fleet
            .buses
            .iter()
            .filter(|b| b.assigned == Some(0))
            .map(|b| b.id)
            .collect();
        let (_, retire) = r.run(Command::RemoveLineBus(0));
        assert_eq!(retire.len(), 1);
        assert!(running.contains(&retire[0]));
        // Unknown line: nothing.
        let (reply, _) = r.run(Command::RemoveLineBus(42));
        assert_eq!(reply, Reply::default());
        let (reply, _) = r.run(Command::AddLineBus(42));
        assert!(reply.say.is_some());
    }

    #[test]
    fn timetable_times_stay_in_range() {
        let mut r = Rig::new();
        r.line(None);
        let t = |r: &Rig| r.lines.0[0].timetable;
        for _ in 0..200 {
            r.run(Command::ShiftTimetable {
                line: 0,
                field: TimeField::Interval,
                delta: 5,
            });
        }
        assert_eq!(t(&r).interval, 60);
        for _ in 0..200 {
            r.run(Command::ShiftTimetable {
                line: 0,
                field: TimeField::Interval,
                delta: -5,
            });
        }
        assert_eq!(t(&r).interval, 5);
        r.run(Command::ShiftTimetable {
            line: 0,
            field: TimeField::First,
            delta: 100_000,
        });
        assert_eq!(t(&r).first, t(&r).last);
        r.run(Command::ShiftTimetable {
            line: 0,
            field: TimeField::Last,
            delta: 100_000,
        });
        assert_eq!(t(&r).last, 1439);
        // A line that does not exist is ignored.
        r.run(Command::ShiftTimetable {
            line: 9,
            field: TimeField::First,
            delta: 1,
        });
    }

    #[test]
    fn stop_rules_can_be_set_estimated_and_cleared() {
        let mut r = Rig::new();
        r.line(None);
        let n = r.lines.0[0].rules.len();
        assert!(n >= 3);
        r.run(Command::EstimateDue { line: 0 });
        assert!(r.lines.0[0].rules.iter().all(|x| x.due.is_some()));
        r.run(Command::ShiftStopDue {
            line: 0,
            visit: 1,
            delta: 5,
        });
        let before = r.lines.0[0].rules[1].due;
        r.run(Command::ShiftStopDue {
            line: 0,
            visit: 1,
            delta: -1,
        });
        assert_eq!(r.lines.0[0].rules[1].due, before.map(|d| d - 1));
        // The first and last visit can never be a terminus.
        r.run(Command::ToggleTerminus { line: 0, visit: 0 });
        r.run(Command::ToggleTerminus {
            line: 0,
            visit: (n - 1) as u8,
        });
        assert!(!r.lines.0[0].rules[0].terminus && !r.lines.0[0].rules[n - 1].terminus);
        r.run(Command::ToggleTerminus { line: 0, visit: 1 });
        assert!(r.lines.0[0].rules[1].terminus);
        r.run(Command::ToggleTerminus { line: 0, visit: 1 });
        assert!(!r.lines.0[0].rules[1].terminus);
        // Out of range visits are ignored.
        r.run(Command::ShiftStopDue {
            line: 0,
            visit: 200,
            delta: 1,
        });
        r.run(Command::ClearStopRules { line: 0 });
        assert!(r.lines.0[0].rules.iter().all(|x| *x == StopRule::default()));
    }

    #[test]
    fn shifts_groups_and_fares() {
        let mut r = Rig::new();
        r.line(None);
        r.run(Command::ToggleDepotShift { depot: 0, shift: 1 });
        assert_eq!(r.roster.depot_mask(0), roster::ALL_SHIFTS ^ 0b010);
        r.run(Command::ToggleDepotShift { depot: 0, shift: 1 });
        assert_eq!(r.roster.depot_mask(0), roster::ALL_SHIFTS);
        r.run(Command::ToggleBusShift { bus: 7, shift: 0 });
        assert_ne!(r.roster.bus_mask(7), roster::ALL_SHIFTS);
        r.run(Command::SetLineGroup { line: 0, group: 2 });
        assert_ne!(r.roster.group(0), Group::All);
        r.run(Command::SetLineGroup { line: 0, group: 0 });
        assert_eq!(r.roster.group(0), Group::All);
        // Unknown lines get no group.
        r.run(Command::SetLineGroup { line: 5, group: 2 });
        assert!(r.roster.line_group.is_empty());
        let f = r.lines.0[0].fare;
        r.run(Command::StepFare { line: 0, dir: 1 });
        assert!(r.lines.0[0].fare > f);
        r.run(Command::StepFareAll { dir: -1 });
        r.run(Command::StepFareAll { dir: -1 });
        assert!(r.lines.0[0].fare < f);
    }

    #[test]
    fn fixed_drivers_cycle_through_free_drivers_and_back() {
        let mut r = Rig::new();
        for id in [1, 2] {
            r.staff.drivers.push(Driver {
                id,
                name: format!("D{id}"),
                skill: 3,
                shift: Shift::Early,
                wage: 10.0,
                bus: None,
            });
        }
        let cur = |r: &Rig| r.roster.bus_driver.get(&9).copied();
        r.run(Command::CycleBusDriver(9));
        assert_eq!(cur(&r), Some(1));
        // Driver 1 is taken by bus 9; another bus only sees driver 2.
        r.run(Command::CycleBusDriver(10));
        assert_eq!(r.roster.bus_driver.get(&10), Some(&2));
        r.run(Command::CycleBusDriver(9));
        assert_eq!(cur(&r), None);
    }
}
