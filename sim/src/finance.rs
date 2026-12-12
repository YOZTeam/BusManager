//! Finance menu (opens from the money balance): profit graphs, loans and ticket prices.
//!
//! * Graphs: every game hour the income, costs and balance are recorded; the menu shows the last
//!   24 hours or the last 14 days, plus the profit of every line.
//! * Loans: borrow from the bank, pay it back in monthly installments (with interest) or all at once.
//! * Tickets: every line has its own ticket price. Expensive tickets earn more per rider but fewer
//!   people come; cheap tickets fill the buses but earn less per rider.

use bevy_ecs::prelude::*;
use bevy_time::{Real, Time};
use serde::{Deserialize, Serialize};

use crate::{core::Economy, ops::GameClock, util::fmt_money};

/// Ticket price every new line starts with.
pub const BASE_FARE: f64 = 1.5;
pub const MIN_FARE: f64 = 0.2;
pub const MAX_FARE: f64 = 6.0;
pub const FARE_STEP: f64 = 0.1;

/// Loan offers: (amount, months).
pub const OFFERS: [(f64, u32); 4] = [
    (10_000.0, 12),
    (25_000.0, 18),
    (50_000.0, 24),
    (100_000.0, 36),
];
pub const MONTHLY_RATE: f64 = 0.015;
pub fn default_rate() -> f64 {
    MONTHLY_RATE
}
/// Hours of history that are kept (30 game days).
pub const KEEP_HOURS: usize = 24 * 30;

pub fn default_fare() -> f64 {
    BASE_FARE
}

/// How many people are willing to ride at `fare`, compared with the base price (1.0). Half price
/// brings up to 60% more riders, double price keeps about 40%.
pub fn fare_factor(fare: f64) -> f32 {
    let r = fare / BASE_FARE;
    ((2.0 / (1.0 + r * r)) as f32).clamp(0.0, 1.6)
}

pub fn step_fare(fare: f64, dir: i8) -> f64 {
    let n = (fare / FARE_STEP).round() + dir as f64;
    (n * FARE_STEP).clamp(MIN_FARE, MAX_FARE)
}

// --- Loans -------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
pub struct Loan {
    /// Still owed (without future interest).
    pub left: f64,
    pub installment: f64,
    pub months: u32,
    /// Interest per month (set by the game mode when the loan was taken).
    #[serde(default = "default_rate")]
    pub rate: f64,
}

/// Monthly payment that pays off `p` in `n` months at `MONTHLY_RATE`.
pub fn installment(p: f64, n: u32, r: f64) -> f64 {
    p * r / (1.0 - (1.0 + r).powi(-(n as i32)))
}

impl Loan {
    pub fn new(amount: f64, months: u32, rate: f64) -> Self {
        Self {
            left: amount,
            installment: installment(amount, months, rate),
            months,
            rate,
        }
    }

    /// One monthly payment. Returns (total paid, interest part).
    pub fn pay_month(&mut self) -> (f64, f64) {
        let interest = self.left * self.rate;
        let due = if self.months <= 1 {
            self.left + interest
        } else {
            self.installment.min(self.left + interest)
        };
        self.left = (self.left + interest - due).max(0.0);
        self.months = self.months.saturating_sub(1);
        if self.months == 0 {
            self.left = 0.0;
        }
        (due, interest)
    }

    pub fn done(&self) -> bool {
        self.left < 0.01
    }
}

// --- State -------------------------------------------------------------------------------------------

/// One game hour of the books.
#[derive(Clone, Copy, Serialize, Deserialize, Debug, Default)]
pub struct Rec {
    pub hour: u64,
    pub income: f64,
    pub costs: f64,
    pub balance: f64,
}

impl Rec {
    pub fn profit(&self) -> f64 {
        self.income - self.costs
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Tab {
    #[default]
    Overview,
    Loans,
    Tickets,
    Contracts,
}

#[derive(Resource, Default)]
pub struct Finance {
    pub open: bool,
    pub tab: Tab,
    /// Graph range: false = last 24 hours, true = last 14 days.
    pub days: bool,
    pub loans: Vec<Loan>,
    pub history: Vec<Rec>,
    pub version: u32,
    pub started: bool,
    pub last_hour: u64,
    pub last_day: u64,
    pub mark: (f64, f64),
}

impl Finance {
    pub fn debt(&self) -> f64 {
        self.loans.iter().map(|l| l.left).sum()
    }

    /// Profit of the last `hours` recorded hours.
    pub fn profit_of_last(&self, hours: usize) -> f64 {
        self.history.iter().rev().take(hours).map(Rec::profit).sum()
    }

    /// Chart values: (profit, balance) per bar, oldest first, and the label of the first and last bar.
    pub fn series(&self, days: bool) -> (Vec<f64>, Vec<f64>, String, String) {
        if !days {
            let recs: Vec<&Rec> = self.history.iter().rev().take(24).rev().collect();
            let label = |r: Option<&&Rec>| {
                r.map(|r| format!("Day {} {:02}:00", r.hour / 24 + 1, r.hour % 24))
                    .unwrap_or_default()
            };
            return (
                recs.iter().map(|r| r.profit()).collect(),
                recs.iter().map(|r| r.balance).collect(),
                label(recs.first()),
                label(recs.last()),
            );
        }
        let mut profit: Vec<(u64, f64)> = Vec::new();
        let mut balance: Vec<f64> = Vec::new();
        for r in &self.history {
            let d = r.hour / 24;
            if profit.last().map(|x| x.0) != Some(d) {
                profit.push((d, 0.0));
                balance.push(0.0);
            }
            profit.last_mut().unwrap().1 += r.profit();
            *balance.last_mut().unwrap() = r.balance;
        }
        let skip = profit.len().saturating_sub(14);
        let first = profit.get(skip).map(|x| format!("Day {}", x.0 + 1));
        let last = profit.last().map(|x| format!("Day {}", x.0 + 1));
        (
            profit[skip..].iter().map(|x| x.1).collect(),
            balance[skip..].to_vec(),
            first.unwrap_or_default(),
            last.unwrap_or_default(),
        )
    }
}

// --- Saving ------------------------------------------------------------------------------------------

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct FinSave {
    #[serde(default)]
    pub loans: Vec<Loan>,
    #[serde(default)]
    pub history: Vec<Rec>,
}

pub fn collect(fin: &Finance) -> FinSave {
    FinSave {
        loans: fin.loans.clone(),
        history: fin.history.clone(),
    }
}

pub fn restore(s: &FinSave) -> Finance {
    let mut history = s.history.clone();
    let cut = history.len().saturating_sub(KEEP_HOURS);
    history.drain(..cut);
    Finance {
        loans: s.loans.iter().filter(|l| !l.done()).copied().collect(),
        history,
        ..Finance::default()
    }
}

// --- Systems -----------------------------------------------------------------------------------------

/// Records the books every game hour and collects the loan installments on the monthly pay day.
pub fn fin_daily(
    clock: Res<GameClock>,
    mut eco: ResMut<Economy>,
    mut fin: ResMut<Finance>,
    real: Res<Time<Real>>,
    upgrades: Res<crate::stopup::StopUpgrades>,
) {
    let hour = (clock.abs / 60.0) as u64;
    let day = hour / 24;
    if !fin.started {
        fin.started = true;
        fin.last_hour = fin.history.last().map_or(hour, |r| r.hour + 1).min(hour);
        fin.last_day = day;
        fin.mark = (eco.income, eco.costs);
        return;
    }
    if day > fin.last_day {
        fin.last_day = day;
        if (day + 1).is_multiple_of(30) {
            let up = upgrades.monthly_cost();
            eco.money -= up;
            eco.costs += up;
        }
        if (day + 1).is_multiple_of(30) && !fin.loans.is_empty() {
            let mut total = 0.0;
            let mut interest = 0.0;
            for l in fin.loans.iter_mut() {
                let (t, i) = l.pay_month();
                total += t;
                interest += i;
            }
            fin.loans.retain(|l| !l.done());
            eco.money -= total;
            eco.costs += interest;
            eco.say(
                &real,
                format!("Bank: paid {} loan installment", fmt_money(total)),
            );
            fin.version += 1;
        }
    }
    if hour > fin.last_hour {
        let rec = Rec {
            hour: fin.last_hour.max(hour - 1),
            income: eco.income - fin.mark.0,
            costs: eco.costs - fin.mark.1,
            balance: eco.money,
        };
        fin.mark = (eco.income, eco.costs);
        fin.last_hour = hour;
        fin.history.push(rec);
        let cut = fin.history.len().saturating_sub(KEEP_HOURS);
        fin.history.drain(..cut);
        fin.version += 1;
    }
}
