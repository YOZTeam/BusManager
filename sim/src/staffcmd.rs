//! Staff commands (group 3 of the command layer, see `commands`): hiring and firing drivers and
//! workers, moving workers between depots, work hours and the company's own ticket inspectors.

use crate::crew::{Crew, Role};
use crate::extdepot::ExtDepots;
use crate::inspect::{Inspectors, MAX_OWN};
use crate::ops::Staff;
use crate::reply::Reply;
use busmanager_proto::Command;

/// Everything a staff command may read or change.
pub struct StaffWorld<'a> {
    pub staff: &'a mut Staff,
    pub crew: &'a mut Crew,
    pub insp: &'a mut Inspectors,
    pub ext: &'a ExtDepots,
}

impl StaffWorld<'_> {
    /// Runs one command. `None` = not a staff command.
    pub fn apply(&mut self, command: &Command) -> Option<Reply> {
        Some(match command {
            Command::HireDriver(id) => match self.staff.hire(*id) {
                Some(name) => Reply::say(format!("{name} hired · paid daily at midnight")),
                None => Reply::silent(),
            },
            Command::FireDriver(id) => match self.staff.fire(*id) {
                Ok(name) => Reply::say(format!("{name} left the company")),
                Err(why) => Reply::refuse(why),
            },
            Command::HireWorker { id, depot } => {
                // A depot that does not exist means the main depot.
                let depot = (*depot as usize).min(self.ext.list.len());
                match self.crew.hire(*id, depot) {
                    Some(name) => Reply::say(format!(
                        "{name} hired at {} · paid daily at midnight",
                        self.ext.depot_name(depot)
                    )),
                    None => Reply::silent(),
                }
            }
            Command::FireWorker(id) => match self.crew.fire(*id) {
                Some(name) => Reply::say(format!("{name} left the company")),
                None => Reply::silent(),
            },
            Command::MoveWorker { id, depot } => {
                let depot = *depot as usize;
                if depot > self.ext.list.len() {
                    return Some(Reply::silent());
                }
                match self.crew.workers.iter_mut().find(|w| w.id == *id) {
                    Some(w) => {
                        w.depot = depot;
                        let msg = format!("{} now works at {}", w.name, self.ext.depot_name(depot));
                        self.crew.version += 1;
                        Reply::say(msg)
                    }
                    None => Reply::silent(),
                }
            }
            Command::ShiftWorkHours { role, end, steps } => {
                if let Some(role) = Role::from_index(*role as usize) {
                    self.crew.shift_hours(role, *end, *steps as i32);
                }
                Reply::silent()
            }
            Command::ChangeInspectors(d) => {
                if *d > 0 {
                    if self.insp.own >= MAX_OWN {
                        return Some(Reply::refuse(format!("At most {MAX_OWN} own inspectors")));
                    }
                    self.insp.own += 1;
                    Reply::say("Inspector hired")
                } else if self.insp.own > 0 {
                    self.insp.own -= 1;
                    Reply::say("Inspector dismissed")
                } else {
                    Reply::silent()
                }
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crew::Worker;
    use crate::ops::{Driver, Shift};

    fn driver(id: u32) -> Driver {
        Driver {
            id,
            name: format!("D{id}"),
            skill: 3,
            shift: Shift::Early,
            wage: 10.0,
            bus: None,
        }
    }

    fn worker(id: u32) -> Worker {
        Worker {
            id,
            role: Role::Mechanic,
            name: format!("W{id}"),
            skill: 3,
            wage: 10.0,
            depot: 0,
        }
    }

    struct Rig {
        staff: Staff,
        crew: Crew,
        insp: Inspectors,
        ext: ExtDepots,
    }

    impl Rig {
        fn new() -> Self {
            Rig {
                staff: Staff::default(),
                crew: Crew::default(),
                insp: Inspectors::default(),
                ext: ExtDepots::default(),
            }
        }
        fn run(&mut self, c: Command) -> Reply {
            StaffWorld {
                staff: &mut self.staff,
                crew: &mut self.crew,
                insp: &mut self.insp,
                ext: &self.ext,
            }
            .apply(&c)
            .expect("a staff command")
        }
    }

    #[test]
    fn drivers_are_hired_from_candidates_and_fired() {
        let mut r = Rig::new();
        r.staff.candidates.push(driver(5));
        assert_eq!(r.run(Command::HireDriver(99)), Reply::default());
        let reply = r.run(Command::HireDriver(5));
        assert_eq!(
            reply.say.as_deref(),
            Some("D5 hired · paid daily at midnight")
        );
        assert_eq!(r.staff.drivers.len(), 1);
        assert!(r.staff.candidates.is_empty());
        // Hiring twice does nothing more.
        assert_eq!(r.run(Command::HireDriver(5)), Reply::default());
        // A driver on the road cannot be fired.
        r.staff.drivers[0].bus = Some(1);
        let reply = r.run(Command::FireDriver(5));
        assert!(reply.say.unwrap().contains("on the road"));
        assert_eq!(r.staff.drivers.len(), 1);
        r.staff.drivers[0].bus = None;
        assert_eq!(
            r.run(Command::FireDriver(5)).say.as_deref(),
            Some("D5 left the company")
        );
        assert!(r.staff.drivers.is_empty());
    }

    #[test]
    fn workers_are_hired_moved_and_fired() {
        let mut r = Rig::new();
        r.crew.candidates.push(worker(70001));
        // A depot number that does not exist falls back to the main depot.
        let reply = r.run(Command::HireWorker {
            id: 70001,
            depot: 9,
        });
        assert!(reply.say.unwrap().contains("hired at Main depot"));
        assert_eq!(r.crew.workers[0].depot, 0);
        // Moving to a depot that does not exist is ignored.
        assert_eq!(
            r.run(Command::MoveWorker {
                id: 70001,
                depot: 3
            }),
            Reply::default()
        );
        assert_eq!(r.crew.workers[0].depot, 0);
        let reply = r.run(Command::MoveWorker {
            id: 70001,
            depot: 0,
        });
        assert!(reply.say.unwrap().contains("now works at Main depot"));
        assert_eq!(r.run(Command::FireWorker(1)), Reply::default());
        assert_eq!(
            r.run(Command::FireWorker(70001)).say.as_deref(),
            Some("W70001 left the company")
        );
        assert!(r.crew.workers.is_empty());
    }

    #[test]
    fn work_hours_wrap_around_the_day() {
        let mut r = Rig::new();
        let before = r.crew.hours[0];
        r.run(Command::ShiftWorkHours {
            role: 0,
            end: false,
            steps: 1,
        });
        assert_eq!(r.crew.hours[0].0, (before.0 + crate::crew::STEP) % 1440);
        r.run(Command::ShiftWorkHours {
            role: 0,
            end: true,
            steps: -48,
        });
        assert_eq!(r.crew.hours[0].1, before.1);
        // A role that does not exist is ignored.
        r.run(Command::ShiftWorkHours {
            role: 9,
            end: true,
            steps: 1,
        });
        assert_eq!(r.crew.hours[1], Crew::default().hours[1]);
    }

    #[test]
    fn own_inspectors_are_limited() {
        let mut r = Rig::new();
        assert_eq!(r.run(Command::ChangeInspectors(-1)), Reply::default());
        for _ in 0..MAX_OWN {
            assert_eq!(
                r.run(Command::ChangeInspectors(1)).say.as_deref(),
                Some("Inspector hired")
            );
        }
        assert!(r
            .run(Command::ChangeInspectors(1))
            .say
            .unwrap()
            .starts_with("At most"));
        assert_eq!(r.insp.own, MAX_OWN);
        r.run(Command::ChangeInspectors(-1));
        assert_eq!(r.insp.own, MAX_OWN - 1);
    }
}
