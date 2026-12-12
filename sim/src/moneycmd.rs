//! Money and research commands (group 5 of the command layer, see `commands`): bank loans,
//! contracts, researches and map tiles.

use crate::contracts::{can_sign, Contract, Contracts, Ctx, NEGOTIATION_FEE, NEGOTIATION_HOURS};
use crate::core::Economy;
use crate::finance::{Finance, Loan, OFFERS};
use crate::reply::Reply;
use crate::research::{can_research, dir_cost, dir_days, tile_label, Research, TECHS};
use crate::session::GameMode;
use crate::util::fmt_money;
use busmanager_proto::Command;

/// Everything a money or research command may read or change.
pub struct MoneyWorld<'a> {
    pub eco: &'a mut Economy,
    pub fin: &'a mut Finance,
    pub research: &'a mut Research,
    pub con: &'a mut Contracts,
    pub mode: GameMode,
    /// Game minute now.
    pub now: f64,
    /// No tile download is running and none has failed.
    pub tiles_idle: bool,
    pub company: &'a str,
    /// What offers are worth to the company right now.
    pub ctx: Ctx,
}

impl MoneyWorld<'_> {
    /// Runs one command. `None` = not a money or research command. `RetryTiles` and `CancelTiles`
    /// work on the download thread and are done by the system.
    pub fn apply(&mut self, command: &Command) -> Option<Reply> {
        Some(match command {
            Command::TakeLoan(i) => self.take_loan(*i),
            Command::RepayLoan(i) => self.repay_loan(*i),
            Command::SignContract(id) => self.sign(*id),
            Command::NegotiateContract(id) => self.negotiate(*id),
            Command::DeclineContract(id) => {
                self.con.inbox.retain(|x| x.id != *id);
                if self.con.mission.is_some_and(|m| m.0 == *id) {
                    self.con.mission = None;
                }
                self.fin.version += 1;
                Reply::default()
            }
            Command::CancelContract(i) => self.cancel(*i),
            Command::StartResearch(i) => self.start_research(*i),
            Command::StartTile { x, y } => self.start_tile((*x as i32, *y as i32)),
            _ => return None,
        })
    }

    pub fn take_loan(&mut self, i: u8) -> Reply {
        let Some(&(amount, months)) = OFFERS.get(i as usize) else {
            return Reply::default();
        };
        let (max_debt, rate) = (self.mode.max_debt(), self.mode.loan_rate());
        if self.fin.debt() + amount > max_debt + 0.5 {
            return Reply::refuse(format!(
                "The bank lends at most {} in total (you owe {})",
                fmt_money(max_debt),
                fmt_money(self.fin.debt())
            ));
        }
        self.fin.loans.push(Loan::new(amount, months, rate));
        self.eco.money += amount;
        self.fin.version += 1;
        Reply::say(format!("Loan of {} approved", fmt_money(amount)))
    }

    pub fn repay_loan(&mut self, i: u8) -> Reply {
        let Some(l) = self.fin.loans.get(i as usize).copied() else {
            return Reply::default();
        };
        if self.eco.money < l.left {
            return Reply::refuse(format!("You need {} to repay this loan", fmt_money(l.left)));
        }
        self.eco.money -= l.left;
        self.fin.loans.remove(i as usize);
        self.fin.version += 1;
        Reply::say("Loan repaid")
    }

    pub fn sign(&mut self, id: u32) -> Reply {
        let Some(o) = self.con.find(id).cloned() else {
            return Reply::default();
        };
        if let Err(msg) = can_sign(self.con, &o, &self.ctx) {
            return Reply::refuse(msg);
        }
        if self.con.mission.is_some_and(|m| m.0 == id) {
            return Reply::refuse("The researchers are still negotiating this one");
        }
        self.con.market.retain(|x| x.id != id);
        self.con.inbox.retain(|x| x.id != id);
        self.con.active.push(Contract {
            kind: o.kind,
            partner: o.partner.clone(),
            effect: o.effect,
            fee: o.fee,
            months_left: o.months,
            signed: (self.now / 1440.0) as u64,
        });
        self.fin.version += 1;
        Reply::say(format!(
            "{} signed a contract with {}",
            self.company, o.partner
        ))
    }

    pub fn negotiate(&mut self, id: u32) -> Reply {
        let Some(o) = self.con.find(id) else {
            return Reply::default();
        };
        if o.negotiated {
            return Reply::refuse("This offer has been negotiated already");
        }
        if self.con.mission.is_some() {
            return Reply::refuse("The researchers' team is busy with another negotiation");
        }
        if self.eco.money < NEGOTIATION_FEE {
            return Reply::refuse(format!(
                "A negotiation costs {}",
                fmt_money(NEGOTIATION_FEE)
            ));
        }
        self.eco.money -= NEGOTIATION_FEE;
        self.eco.costs += NEGOTIATION_FEE;
        let hour = (self.now / 60.0) as u64;
        self.con.mission = Some((id, hour + NEGOTIATION_HOURS));
        self.fin.version += 1;
        Reply::say("Researchers' team sent to negotiate (2 days)")
    }

    pub fn cancel(&mut self, i: u8) -> Reply {
        let i = i as usize;
        let Some(c) = self.con.active.get(i).cloned() else {
            return Reply::default();
        };
        let penalty = if c.kind.we_pay() { c.fee } else { 0.0 };
        if self.eco.money < penalty {
            return Reply::refuse(format!("Cancelling costs {}", fmt_money(penalty)));
        }
        self.eco.money -= penalty;
        self.eco.costs += penalty;
        self.con.active.remove(i);
        self.fin.version += 1;
        Reply::say(format!("Contract with {} cancelled", c.partner))
    }

    pub fn busy(&self) -> bool {
        self.research.active.is_some() || self.research.tile_active.is_some()
    }

    pub fn start_research(&mut self, i: u8) -> Reply {
        let i = i as usize;
        let Some(t) = TECHS.get(i) else {
            return Reply::default();
        };
        if self.research.done[i] || self.busy() {
            return Reply::default();
        }
        if t.needs.is_some_and(|n| !self.research.done[n]) {
            return Reply::default();
        }
        if self.mode != GameMode::Sandbox && self.eco.money < t.cost {
            return Reply::refuse(format!(
                "Not enough money: this research costs {}",
                fmt_money(t.cost)
            ));
        }
        self.research.version += 1;
        if self.mode == GameMode::Sandbox {
            // Sandbox: no cost, no waiting.
            self.research.done[i] = true;
            return Reply::say(format!("Research finished: {}", t.name));
        }
        self.eco.money -= t.cost;
        self.eco.costs += t.cost;
        self.research.active = Some((i, self.now + t.days * 1440.0));
        Reply::say(format!("Research started: {}", t.name))
    }

    pub fn start_tile(&mut self, t: (i32, i32)) -> Reply {
        if self.busy() || !self.tiles_idle || !can_research(self.research, t) {
            return Reply::default();
        }
        let n = self.research.grid.len();
        let (cost, days) = (dir_cost(n), dir_days(n));
        if self.mode != GameMode::Sandbox && self.eco.money < cost {
            return Reply::refuse(format!(
                "Not enough money: this research costs {}",
                fmt_money(cost)
            ));
        }
        self.research.version += 1;
        if self.mode == GameMode::Sandbox {
            self.research.grid.push(t);
            return Reply::default();
        }
        self.eco.money -= cost;
        self.eco.costs += cost;
        self.research.tile_active = Some((t, self.now + days * 1440.0));
        Reply::say(format!("Research started: map tile {}", tile_label(t)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::{Kind, Offer};

    struct Rig {
        eco: Economy,
        fin: Finance,
        research: Research,
        con: Contracts,
        mode: GameMode,
        now: f64,
        buses: usize,
        tiles_idle: bool,
    }

    impl Rig {
        fn new() -> Self {
            let mut eco = Economy::default();
            eco.money = 100_000.0;
            let mut con = Contracts::default();
            con.market.push(offer(1, Kind::Fuel));
            con.inbox.push(offer(2, Kind::Ads));
            Rig {
                eco,
                fin: Finance::default(),
                research: Research::default(),
                con,
                mode: GameMode::Realistic,
                now: 5000.0,
                buses: 0,
                tiles_idle: true,
            }
        }

        fn run(&mut self, c: Command) -> Reply {
            let ctx = Ctx::new(&self.fin, self.buses, 0, 0.0);
            MoneyWorld {
                eco: &mut self.eco,
                fin: &mut self.fin,
                research: &mut self.research,
                con: &mut self.con,
                mode: self.mode,
                now: self.now,
                tiles_idle: self.tiles_idle,
                company: "Acme",
                ctx,
            }
            .apply(&c)
            .expect("a money command")
        }
    }

    fn offer(id: u32, kind: Kind) -> Offer {
        Offer {
            id,
            kind,
            partner: "Partner".into(),
            effect: 0.1,
            fee: 200.0,
            months: 6,
            expires: 100,
            negotiated: false,
        }
    }

    #[test]
    fn loans_are_limited_taken_and_repaid() {
        let mut r = Rig::new();
        let money = r.eco.money;
        assert!(r
            .run(Command::TakeLoan(0))
            .say
            .unwrap()
            .contains("approved"));
        assert_eq!(r.fin.loans.len(), 1);
        assert!((r.eco.money - money - OFFERS[0].0).abs() < 0.01);
        // An offer that does not exist.
        assert_eq!(r.run(Command::TakeLoan(99)), Reply::default());
        // Total debt is capped by the game mode.
        for _ in 0..40 {
            r.run(Command::TakeLoan(0));
        }
        assert!(r.fin.debt() <= r.mode.max_debt() + 0.5);
        assert!(r.run(Command::TakeLoan(0)).say.unwrap().contains("at most"));
        // Repaying needs the money, then removes the loan.
        r.eco.money = 1.0;
        assert!(r
            .run(Command::RepayLoan(0))
            .say
            .unwrap()
            .contains("You need"));
        let n = r.fin.loans.len();
        r.eco.money = 1_000_000.0;
        assert_eq!(
            r.run(Command::RepayLoan(0)).say.as_deref(),
            Some("Loan repaid")
        );
        assert_eq!(r.fin.loans.len(), n - 1);
        assert_eq!(r.run(Command::RepayLoan(200)), Reply::default());
    }

    #[test]
    fn contracts_are_signed_once_per_kind_and_cancelled_with_a_penalty() {
        let mut r = Rig::new();
        let reply = r.run(Command::SignContract(1));
        assert_eq!(
            reply.say.as_deref(),
            Some("Acme signed a contract with Partner")
        );
        assert_eq!(r.con.active.len(), 1);
        assert_eq!(r.con.active[0].signed, 3);
        assert!(r.con.find(1).is_none());
        // Adverts need two buses.
        assert!(r
            .run(Command::SignContract(2))
            .say
            .unwrap()
            .contains("2 buses"));
        r.buses = 2;
        r.run(Command::SignContract(2));
        assert_eq!(r.con.active.len(), 2);
        // Unknown offers are ignored.
        assert_eq!(r.run(Command::SignContract(77)), Reply::default());
        // Cancelling a supply contract costs one fee; an advert is free to drop.
        let money = r.eco.money;
        r.run(Command::CancelContract(0));
        assert!((money - r.eco.money - 200.0).abs() < 0.01);
        let money = r.eco.money;
        r.run(Command::CancelContract(0));
        assert_eq!(r.eco.money, money);
        assert!(r.con.active.is_empty());
        assert_eq!(r.run(Command::CancelContract(0)), Reply::default());
    }

    #[test]
    fn negotiating_sends_one_team_and_declining_recalls_it() {
        let mut r = Rig::new();
        let money = r.eco.money;
        r.run(Command::NegotiateContract(1));
        assert_eq!(r.con.mission, Some((1, 83 + NEGOTIATION_HOURS)));
        assert!((money - r.eco.money - NEGOTIATION_FEE).abs() < 0.01);
        // The team is busy, and an offer in negotiation cannot be signed.
        assert!(r
            .run(Command::NegotiateContract(2))
            .say
            .unwrap()
            .contains("busy"));
        assert!(r
            .run(Command::SignContract(1))
            .say
            .unwrap()
            .contains("negotiating"));
        r.run(Command::DeclineContract(1));
        // Only inbox offers go away when declined; the mission of this offer is recalled.
        assert_eq!(r.con.mission, None);
        r.run(Command::DeclineContract(2));
        assert!(r.con.inbox.is_empty());
        // An offer that was negotiated already cannot be negotiated again.
        r.con.market[0].negotiated = true;
        assert!(r
            .run(Command::NegotiateContract(1))
            .say
            .unwrap()
            .contains("already"));
        r.con.market[0].negotiated = false;
        r.eco.money = 1.0;
        assert!(r
            .run(Command::NegotiateContract(1))
            .say
            .unwrap()
            .contains("costs"));
    }

    #[test]
    fn researches_cost_money_and_time_except_in_sandbox() {
        let mut r = Rig::new();
        let cost = TECHS[0].cost;
        let money = r.eco.money;
        assert!(r
            .run(Command::StartResearch(0))
            .say
            .unwrap()
            .contains("started"));
        assert!((money - r.eco.money - cost).abs() < 0.01);
        assert_eq!(
            r.research.active,
            Some((0, 5000.0 + TECHS[0].days * 1440.0))
        );
        // Only one at a time.
        assert_eq!(r.run(Command::StartResearch(1)), Reply::default());
        r.research.active = None;
        // Done ones, unknown ones and ones that need another first are ignored.
        r.research.done[0] = true;
        assert_eq!(r.run(Command::StartResearch(0)), Reply::default());
        assert_eq!(r.run(Command::StartResearch(250)), Reply::default());
        let locked = TECHS.iter().position(|t| t.needs.is_some()).unwrap();
        r.research.done[TECHS[locked].needs.unwrap()] = false;
        assert_eq!(
            r.run(Command::StartResearch(locked as u8)),
            Reply::default()
        );
        // Money.
        r.eco.money = 1.0;
        let free = TECHS.iter().position(|t| t.needs.is_none() && t.cost > 1.0);
        let i = (0..TECHS.len()).find(|i| !r.research.done[*i] && TECHS[*i].needs.is_none());
        if let (Some(_), Some(i)) = (free, i) {
            assert!(r
                .run(Command::StartResearch(i as u8))
                .say
                .unwrap()
                .contains("Not enough"));
        }
        // Sandbox: instant and free.
        r.mode = GameMode::Sandbox;
        r.eco.money = 0.0;
        let i = (0..TECHS.len())
            .find(|i| !r.research.done[*i] && TECHS[*i].needs.is_none())
            .unwrap();
        r.run(Command::StartResearch(i as u8));
        assert!(r.research.done[i]);
        assert_eq!(r.eco.money, 0.0);
    }

    #[test]
    fn tiles_grow_next_to_the_opened_area_one_at_a_time() {
        let mut r = Rig::new();
        // Not next to the home tile, and the home tile itself.
        assert_eq!(r.run(Command::StartTile { x: 3, y: 3 }), Reply::default());
        assert_eq!(r.run(Command::StartTile { x: 0, y: 0 }), Reply::default());
        let money = r.eco.money;
        assert!(r
            .run(Command::StartTile { x: 1, y: 0 })
            .say
            .unwrap()
            .contains("started"));
        assert!((money - r.eco.money - dir_cost(0)).abs() < 0.01);
        assert_eq!(
            r.research.tile_active,
            Some(((1, 0), 5000.0 + dir_days(0) * 1440.0))
        );
        // Busy: nothing else starts.
        assert_eq!(r.run(Command::StartTile { x: 0, y: 1 }), Reply::default());
        assert_eq!(r.run(Command::StartResearch(0)), Reply::default());
        r.research.tile_active = None;
        // A running or failed download blocks too.
        r.tiles_idle = false;
        assert_eq!(r.run(Command::StartTile { x: 0, y: 1 }), Reply::default());
        r.tiles_idle = true;
        // Sandbox adds the tile at once.
        r.mode = GameMode::Sandbox;
        r.run(Command::StartTile { x: 0, y: 1 });
        assert_eq!(r.research.grid, vec![(0, 1)]);
        // Not enough money.
        r.mode = GameMode::Realistic;
        r.eco.money = 10.0;
        assert!(r
            .run(Command::StartTile { x: 0, y: -1 })
            .say
            .unwrap()
            .contains("Not enough"));
    }

    #[test]
    fn download_commands_are_left_to_the_system() {
        let mut r = Rig::new();
        let ctx = Ctx::new(&r.fin, 0, 0, 0.0);
        let reply = MoneyWorld {
            eco: &mut r.eco,
            fin: &mut r.fin,
            research: &mut r.research,
            con: &mut r.con,
            mode: r.mode,
            now: 0.0,
            tiles_idle: true,
            company: "Acme",
            ctx,
        }
        .apply(&Command::RetryTiles);
        assert!(reply.is_none());
    }
}
