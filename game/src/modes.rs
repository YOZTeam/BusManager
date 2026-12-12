//! What the three game modes change, and the random events of the Realistic mode.
//!
//! * Casual: more money, cheaper wages, slower wear, cheaper fuel, more riders, cheaper loans, no events.
//! * Realistic: the baseline, plus random events (fuel price surge, festival, heavy rain, road works).
//! * Sandbox: unlimited money, no wages, no wear, no events.

pub use busmanager_sim::modes::*;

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
