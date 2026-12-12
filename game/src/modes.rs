//! What the three game modes change, and the random events of the Realistic mode.
//!
//! * Casual: more money, cheaper wages, slower wear, cheaper fuel, more riders, cheaper loans, no events.
//! * Realistic: the baseline, plus random events (fuel price surge, festival, heavy rain, road works).
//! * Sandbox: unlimited money, no wages, no wear, no events.

use bevy::prelude::*;

pub use busmanager_sim::modes::*;

use crate::{ops::GameClock, save::Session, Economy};

pub fn update_conditions(
    clock: Res<GameClock>,
    session: Res<Session>,
    mut cond: ResMut<Conditions>,
    reviews: Res<crate::reviews::Reviews>,
    contracts: Res<crate::contracts::Contracts>,
    fleet: Res<crate::fleet::Fleet>,
    insp: Res<crate::inspect::Inspectors>,
    feed: Res<crate::social::Feed>,
    mut eco: ResMut<Economy>,
    real: Res<Time<Real>>,
) {
    let hour = (clock.abs / 60.0) as u64;
    let day = hour / 24;
    if cond.last_day != day {
        cond.last_day = day;
        if let Some((e, until)) = cond.event {
            if hour >= until {
                eco.say(&real, format!("{} is over", e.name));
                cond.event = None;
            }
        }
        if cond.event.is_none() && session.mode.has_events() && day >= 2 {
            if let Some(e) = pick_event(day) {
                eco.say(&real, format!("{}: {}", e.name, e.text));
                cond.event = Some((e, hour + e.hours));
            }
        }
    }
    if !session.mode.has_events() {
        cond.event = None;
    }
    let (d, c, w) = cond
        .event
        .map_or((1.0, 1.0, 1.0), |(e, _)| (e.demand, e.cost, e.wear));
    let serving: Vec<f32> = fleet
        .buses
        .iter()
        .filter(|b| b.assigned.is_some())
        .map(|b| b.rider_bonus())
        .collect();
    let equipment_riders = if serving.is_empty() {
        0.0
    } else {
        serving.iter().sum::<f32>() / serving.len() as f32
    };
    cond.demand = session.mode.demand_factor()
        * d
        * reviews.demand_mult()
        * contracts.demand_mult()
        * (1.0 + equipment_riders)
        * feed.demand_mult();
    cond.cost = session.mode.cost_factor() * c * contracts.fuel_mult();
    cond.wear = session.mode.wear_factor() * w * contracts.wear_mult();
    cond.income = contracts.income_mult() + insp.income_bonus();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::GameMode;

    #[test]
    fn casual_is_gentler_than_realistic() {
        assert!(GameMode::Casual.cost_factor() < GameMode::Realistic.cost_factor());
        assert!(GameMode::Casual.wear_factor() < GameMode::Realistic.wear_factor());
        assert!(GameMode::Casual.loan_rate() < GameMode::Realistic.loan_rate());
        assert!(GameMode::Casual.max_debt() > GameMode::Realistic.max_debt());
        assert!(GameMode::Casual.demand_factor() > GameMode::Realistic.demand_factor());
        assert_eq!(GameMode::Sandbox.wear_factor(), 0.0);
        assert!(!GameMode::Casual.has_events() && !GameMode::Sandbox.has_events());
        assert!(GameMode::Realistic.has_events());
    }

    #[test]
    fn about_one_day_in_three_starts_an_event() {
        let n = (0..3000u64).filter(|d| pick_event(*d).is_some()).count();
        assert!((600..1200).contains(&n), "{n} events in 3000 days");
        // all kinds show up
        for e in &EVENTS {
            assert!((0..3000u64).any(|d| pick_event(d).is_some_and(|x| x.name == e.name)));
        }
    }
}
