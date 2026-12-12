//! Stop upgrades: shelter, benches and lighting, live information display. Better stops attract more
//! riders and hold more people. Click a stop on the map and use its card to buy the next level.

use bevy::{prelude::*, window::PrimaryWindow};

use crate::{ortho_scale, MapCamera};

pub use busmanager_sim::stopup::*;

pub fn collect(up: &StopUpgrades) -> Vec<(usize, u8)> {
    let mut v: Vec<_> = up.levels.iter().map(|(a, b)| (*a, *b)).collect();
    v.sort();
    v
}

pub fn restore(list: &[(usize, u8)], stops: usize) -> StopUpgrades {
    StopUpgrades {
        levels: list
            .iter()
            .filter(|(s, l)| *s < stops && (1..=3).contains(l))
            .copied()
            .collect(),
    }
}

/// Rings around upgraded stops (bronze, silver, gold) and a preview of the price under the cursor.
pub fn up_gizmos(
    mut gizmos: Gizmos,
    up: Res<StopUpgrades>,
    map: Res<crate::osm::MapData>,
    cam: Single<(&Camera, &GlobalTransform, &Projection), With<MapCamera>>,
    window: Single<&Window, With<PrimaryWindow>>,
) {
    let scale = ortho_scale(cam.2);
    let _ = &window;
    for (&s, &l) in &up.levels {
        let Some(stop) = map.stops.get(s) else {
            continue;
        };
        if stop.removed() {
            continue;
        }
        let c = match l {
            1 => Color::srgb(0.80, 0.52, 0.25),
            2 => Color::srgb(0.78, 0.82, 0.88),
            _ => Color::srgb(1.0, 0.82, 0.2),
        };
        for k in 0..l {
            gizmos.circle_2d(stop.pos, (15.0 + 3.0 * k as f32) * scale, c);
        }
    }
}

/// Hover text: what the stop has.
pub fn tooltip_line(up: &StopUpgrades, stop: usize) -> String {
    up.describe(stop)
        .unwrap_or_else(|| "No upgrades".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn better_stops_draw_and_hold_more() {
        let mut up = StopUpgrades::default();
        assert_eq!(up.demand_mult(3), 1.0);
        assert_eq!(up.cap(3), BASE_CAP);
        up.levels.insert(3, 1);
        assert!(up.demand_mult(3) > 1.0 && up.cap(3) > BASE_CAP);
        up.levels.insert(3, 3);
        assert!(up.demand_mult(3) > 1.3 && up.cap(3) >= 130.0);
        assert_eq!(up.monthly_cost(), 60.0);
    }

    #[test]
    fn saved_upgrades_ignore_stops_that_no_longer_exist() {
        let up = restore(&[(1, 2), (50, 1), (2, 9)], 10);
        assert_eq!(up.levels.len(), 1);
        assert_eq!(up.level(1), 2);
        assert_eq!(collect(&up), vec![(1, 2)]);
    }
}
