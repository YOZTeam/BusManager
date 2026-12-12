//! Non-driver staff: mechanics, researchers, cleaners and service staff. Each role has company
//! work hours (edited in the staff menu, "Work hours" tab); drivers only work on their shifts.
//! While on duty they do their job in the depot without anybody clicking anything.

pub use busmanager_sim::crew::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_wrap_over_midnight() {
        assert!(within((18 * 60, 2 * 60), 23 * 60));
        assert!(within((18 * 60, 2 * 60), 60));
        assert!(!within((18 * 60, 2 * 60), 12 * 60));
        assert!(within((9 * 60, 18 * 60), 9 * 60));
        assert!(!within((9 * 60, 18 * 60), 18 * 60));
    }

    #[test]
    fn hire_fire_and_hours() {
        let mut c = Crew::default();
        c.refresh(1);
        assert_eq!(c.candidates.len(), 16);
        let id = c.candidates[0].id;
        let role = c.candidates[0].role;
        assert!(c.hire(id, 0).is_some());
        assert_eq!(c.count(role), 1);
        assert!(c.power(role, c.hours[role.index()].0) > 0.0);
        assert_eq!(c.power(role, c.hours[role.index()].1), 0.0);
        c.shift_hours(Role::Researcher, false, -2);
        assert_eq!(c.hours[Role::Researcher.index()].0, 8 * 60);
        c.shift_hours(Role::Cleaner, true, -8);
        assert_eq!(c.hours[Role::Cleaner.index()].1, 22 * 60);
        assert!(c.fire(id).is_some());
    }

    #[test]
    fn crew_power_is_counted_per_depot() {
        let mut c = Crew::default();
        c.refresh(1);
        let ids: Vec<u32> = c
            .candidates
            .iter()
            .filter(|w| w.role == Role::Mechanic)
            .map(|w| w.id)
            .take(2)
            .collect();
        c.hire(ids[0], 0);
        c.hire(ids[1], 2);
        let noon = 12 * 60;
        let main = c.power_at(Role::Mechanic, 0, noon);
        let far = c.power_at(Role::Mechanic, 2, noon);
        assert!(main > 0.0 && far > 0.0);
        assert_eq!(c.power_at(Role::Mechanic, 1, noon), 0.0);
        assert_eq!(c.power(Role::Mechanic, noon), main + far);
        assert_eq!(c.workers.iter().find(|w| w.id == ids[1]).unwrap().depot, 2);
    }
}
