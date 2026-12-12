//! Contracts with other companies: offers, negotiation and what signed contracts do.

use crate::util::fmt_money;

use bevy_ecs::prelude::*;
use bevy_math::*;
use serde::{Deserialize, Serialize};

use crate::{finance::Finance, modes::roll};

pub const NEGOTIATION_FEE: f64 = 300.0;
pub const NEGOTIATION_HOURS: u64 = 48;
pub const MAX_INBOX: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Kind {
    Fuel,
    Electricity,
    Parts,
    WiFi,
    Inspectors,
    Ads,
    StopAds,
}

impl Kind {
    pub const SUPPLY: [Kind; 5] = [
        Kind::Fuel,
        Kind::Electricity,
        Kind::Parts,
        Kind::WiFi,
        Kind::Inspectors,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Fuel => "Fuel supply",
            Kind::Electricity => "Electricity",
            Kind::Parts => "Workshop parts",
            Kind::WiFi => "Wi-Fi on buses",
            Kind::Inspectors => "Security company (ticket inspectors)",
            Kind::Ads => "Adverts on buses",
            Kind::StopAds => "Adverts at stops",
        }
    }

    /// We pay a fee (true) or the partner pays us (false).
    pub fn we_pay(self) -> bool {
        !matches!(self, Kind::Ads | Kind::StopAds)
    }

    pub fn effect_text(self, e: f32) -> String {
        match self {
            Kind::Fuel => format!("running costs -{:.0}%", e * 100.0),
            Kind::Electricity => format!("upkeep of stops, stations and depots -{:.0}%", e * 100.0),
            Kind::Parts => format!("bus wear -{:.0}%", e * 100.0),
            Kind::WiFi => format!("riders +{:.1}%", e * 100.0),
            Kind::Inspectors => format!(
                "{} inspectors in groups of 3-5, ticket income +{:.1}%",
                crate::inspect::CONTRACT_STAFF,
                e * 100.0
            ),
            Kind::Ads => format!("{} per bus per month", fmt_money(e as f64)),
            Kind::StopAds => format!("{} per sheltered stop per month", fmt_money(e as f64)),
        }
    }

    pub fn partners(self) -> [&'static str; 3] {
        match self {
            Kind::Fuel => ["Nordoil", "Sunrise Petroleum", "BlueDrop Fuels"],
            Kind::Electricity => ["VoltGrid", "Citylight Energy", "Ampere & Sons"],
            Kind::Parts => ["Gearhouse", "AutoParts Direct", "Cogwheel Supply"],
            Kind::WiFi => ["AirLink", "Waveline", "NetBus Telecom"],
            Kind::Inspectors => [
                "SafeTicket Security",
                "FareCheck Security",
                "Guardline Security",
            ],
            Kind::Ads => ["Brightside Media", "Poster Pop", "Loudcity Ads"],
            Kind::StopAds => ["StreetView Media", "Shelter Ads Co.", "Cornerboard"],
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Offer {
    pub id: u32,
    pub kind: Kind,
    pub partner: String,
    /// What the deal does (a fraction), or the pay per bus / per stop for adverts.
    pub effect: f32,
    /// Monthly fee we pay (supply deals).
    pub fee: f64,
    pub months: u32,
    /// Game day when the offer is gone (inbox offers).
    pub expires: u64,
    pub negotiated: bool,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Contract {
    pub kind: Kind,
    pub partner: String,
    pub effect: f32,
    pub fee: f64,
    pub months_left: u32,
    /// Game day it was signed.
    #[serde(default)]
    pub signed: u64,
}

/// What the offers are worth to this company right now.
#[derive(Clone, Copy, Debug)]
pub struct Ctx {
    pub month_costs: f64,
    pub month_income: f64,
    pub overhead: f64,
    pub buses: usize,
    pub sheltered: usize,
}

impl Ctx {
    pub fn new(fin: &Finance, buses: usize, sheltered: usize, overhead: f64) -> Self {
        let n = fin.history.len().max(1) as f64;
        let scale = 720.0 / n.max(24.0);
        let costs: f64 = fin.history.iter().map(|r| r.costs).sum::<f64>() * scale;
        let income: f64 = fin.history.iter().map(|r| r.income).sum::<f64>() * scale;
        // Little history yet: assume a typical bus
        let floor = 450.0 * buses.max(1) as f64;
        Self {
            month_costs: costs.max(floor),
            month_income: income.max(floor * 1.6),
            overhead,
            buses,
            sheltered,
        }
    }

    /// Money per month a deal is worth.
    pub fn value(&self, kind: Kind, effect: f32) -> f64 {
        let e = effect as f64;
        match kind {
            Kind::Fuel => e * 0.5 * self.month_costs,
            Kind::Parts => e * 0.25 * self.month_costs,
            Kind::Electricity => e * self.overhead,
            Kind::WiFi | Kind::Inspectors => e * self.month_income,
            Kind::Ads => e * self.buses as f64,
            Kind::StopAds => e * self.sheltered as f64,
        }
    }
}

#[derive(Resource, Default)]
pub struct Contracts {
    pub active: Vec<Contract>,
    pub market: Vec<Offer>,
    pub inbox: Vec<Offer>,
    pub next_id: u32,
    /// The researchers' mission: (offer id, game hour it ends).
    pub mission: Option<(u32, u64)>,
    pub started: bool,
    pub last_day: u64,
}

impl Contracts {
    pub fn effect(&self, kind: Kind) -> f32 {
        self.active
            .iter()
            .filter(|c| c.kind == kind)
            .map(|c| c.effect)
            .sum()
    }

    pub fn fuel_mult(&self) -> f32 {
        1.0 - self.effect(Kind::Fuel)
    }
    pub fn wear_mult(&self) -> f32 {
        1.0 - self.effect(Kind::Parts)
    }
    pub fn demand_mult(&self) -> f32 {
        1.0 + self.effect(Kind::WiFi)
    }
    pub fn income_mult(&self) -> f32 {
        1.0 + self.effect(Kind::Inspectors)
    }
    pub fn electricity(&self) -> f32 {
        self.effect(Kind::Electricity)
    }

    pub fn has(&self, kind: Kind) -> bool {
        self.active.iter().any(|c| c.kind == kind)
    }

    /// Monthly money in (adverts) and out (fees) at the current fleet.
    pub fn monthly(&self, ctx: &Ctx) -> (f64, f64) {
        let mut earn = 0.0;
        let mut pay = 0.0;
        for c in &self.active {
            if c.kind.we_pay() {
                pay += c.fee;
            } else {
                earn += ctx.value(c.kind, c.effect);
            }
        }
        (earn, pay)
    }

    pub fn new_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    pub fn find(&self, id: u32) -> Option<&Offer> {
        self.market.iter().chain(&self.inbox).find(|o| o.id == id)
    }
}

// --- Offers ------------------------------------------------------------------------------------------

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A supplier's offer for `kind`, deterministic for the day and seed.
pub fn supply_offer(id: u32, kind: Kind, day: u64, ctx: &Ctx) -> Offer {
    let s = day.wrapping_mul(31).wrapping_add(kind as u64 * 97);
    let (lo, hi) = match kind {
        Kind::Fuel => (0.06, 0.14),
        Kind::Electricity => (0.15, 0.30),
        Kind::Parts => (0.08, 0.18),
        Kind::WiFi => (0.03, 0.07),
        _ => (0.03, 0.06),
    };
    let effect = lerp(lo, hi, roll(s + 1));
    // The fee eats 40-70% of what the deal is worth
    let fee = ctx.value(kind, effect) * lerp(0.4, 0.7, roll(s + 2)) as f64;
    let names = kind.partners();
    Offer {
        id,
        kind,
        partner: names[(roll(s + 3) * 3.0) as usize % 3].to_string(),
        effect,
        fee: (fee / 5.0).round() * 5.0,
        months: if roll(s + 4) < 0.5 { 6 } else { 12 },
        expires: u64::MAX,
        negotiated: false,
    }
}

/// An advertiser knocking on the door (reputation makes them pay more).
pub fn advert_offer(id: u32, kind: Kind, day: u64, score: f32) -> Offer {
    let s = day.wrapping_mul(17).wrapping_add(kind as u64 * 53);
    let (lo, hi) = if kind == Kind::Ads {
        (60.0, 110.0)
    } else {
        (25.0, 45.0)
    };
    let effect = (lerp(lo, hi, roll(s + 1)) * (score / 3.5)).round();
    let names = kind.partners();
    Offer {
        id,
        kind,
        partner: names[(roll(s + 3) * 3.0) as usize % 3].to_string(),
        effect,
        fee: 0.0,
        months: if roll(s + 4) < 0.5 { 6 } else { 12 },
        expires: day + 6,
        negotiated: false,
    }
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Better,
    Same,
    WalksAway,
}

/// How a negotiation ends: reputation makes a better deal more likely.
pub fn negotiation(score: f32, r: f32) -> Outcome {
    let p_better = (0.55 + 0.10 * (score - 3.0)).clamp(0.2, 0.9);
    if r < p_better {
        Outcome::Better
    } else if r < p_better + (1.0 - p_better) * 0.6 {
        Outcome::Same
    } else {
        Outcome::WalksAway
    }
}

/// Signing an offer: `None` when it cannot be signed now (the message says why).
pub fn can_sign(con: &Contracts, o: &Offer, ctx: &Ctx) -> Result<(), String> {
    if con.has(o.kind) {
        return Err(format!("You already have a {} contract", o.kind.label()));
    }
    match o.kind {
        Kind::Ads if ctx.buses < 2 => Err("Adverts need at least 2 buses".into()),
        Kind::StopAds if ctx.sheltered < 3 => {
            Err("Stop adverts need at least 3 upgraded stops (shelter or better)".into())
        }
        _ => Ok(()),
    }
}

pub fn improved(mut o: Offer) -> Offer {
    if o.kind.we_pay() {
        o.fee = (o.fee * 0.85 / 5.0).round() * 5.0;
    } else {
        o.effect = (o.effect * 1.15).round();
    }
    o.negotiated = true;
    o
}

// --- Saving ------------------------------------------------------------------------------------------

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct ContractsSave {
    #[serde(default)]
    pub active: Vec<Contract>,
    #[serde(default)]
    pub market: Vec<Offer>,
    #[serde(default)]
    pub inbox: Vec<Offer>,
    #[serde(default)]
    pub next_id: u32,
    #[serde(default)]
    pub mission: Option<(u32, u64)>,
}

pub fn collect(c: &Contracts) -> ContractsSave {
    ContractsSave {
        active: c.active.clone(),
        market: c.market.clone(),
        inbox: c.inbox.clone(),
        next_id: c.next_id,
        mission: c.mission,
    }
}

pub fn restore(s: &ContractsSave) -> Contracts {
    Contracts {
        active: s.active.clone(),
        market: s.market.clone(),
        inbox: s.inbox.clone(),
        next_id: s.next_id,
        mission: s.mission,
        ..Contracts::default()
    }
}
