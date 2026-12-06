//! Graphics quality: Low, Medium, High and Ultra.
//!
//! What changes: shadows (off / size / number of cascades / soft edges), anti-aliasing, how many
//! buildings, trees and cars fill the depot's surroundings, and (Ultra only) shadows of the far
//! buildings. Everything applies at once while playing.

use bevy::{
    pbr::{
        CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster,
        ShadowFilteringMethod,
    },
    prelude::*,
};

use crate::{depot::Sun, settings::Settings};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quality {
    Low,
    Medium,
    High,
    Ultra,
}

pub const ALL: [Quality; 4] = [Quality::Low, Quality::Medium, Quality::High, Quality::Ultra];

impl Quality {
    pub fn from_level(n: u8) -> Self {
        ALL[(n as usize).min(3)]
    }

    pub fn level(self) -> u8 {
        self as u8
    }

    pub fn name(self) -> &'static str {
        match self {
            Quality::Low => "Low",
            Quality::Medium => "Medium",
            Quality::High => "High",
            Quality::Ultra => "Ultra",
        }
    }

    pub fn next(self) -> Self {
        ALL[(self as usize + 1) % 4]
    }

    pub fn description(self) -> &'static str {
        match self {
            Quality::Low => "No shadows, no smoothing, a quieter city. For weak computers",
            Quality::Medium => "Simple shadows, light smoothing, most of the city",
            Quality::High => "Soft shadows, smooth edges, the whole city",
            Quality::Ultra => "Sharpest shadows, also from far buildings, everything on",
        }
    }

    pub fn shadows(self) -> bool {
        self != Quality::Low
    }

    /// Side of the shadow map in pixels.
    pub fn shadow_map(self) -> usize {
        match self {
            Quality::Low | Quality::Medium => 1024,
            Quality::High => 2048,
            Quality::Ultra => 4096,
        }
    }

    pub fn cascades(self) -> usize {
        match self {
            Quality::Low | Quality::Medium => 2,
            Quality::High => 3,
            Quality::Ultra => 4,
        }
    }

    pub fn shadow_distance(self) -> f32 {
        match self {
            Quality::Low | Quality::Medium => 160.0,
            Quality::High => 260.0,
            Quality::Ultra => 380.0,
        }
    }

    pub fn msaa(self) -> Msaa {
        match self {
            Quality::Low => Msaa::Off,
            Quality::Medium => Msaa::Sample2,
            Quality::High | Quality::Ultra => Msaa::Sample4,
        }
    }

    pub fn soft_shadows(self) -> bool {
        matches!(self, Quality::High | Quality::Ultra)
    }

    /// Shadows from buildings far away too.
    pub fn far_shadows(self) -> bool {
        self == Quality::Ultra
    }
}

/// Marks a thing that is only shown from quality `.0` up (Low = 0 ... Ultra = 3).
#[derive(Component, Clone, Copy)]
pub struct Detail(pub u8);

/// Buildings far away that cast a shadow only on Ultra.
#[derive(Component)]
pub struct FarCaster;

/// Which quality level shows item number `i`: Low keeps half of everything, Medium three
/// quarters, High and Ultra all of it.
pub fn detail_for(i: usize) -> u8 {
    [0, 0, 1, 2][i % 4]
}

#[allow(clippy::too_many_arguments)]
pub fn apply_quality(
    mut commands: Commands,
    settings: Res<Settings>,
    mut shadow_map: ResMut<DirectionalLightShadowMap>,
    mut suns: Query<(Entity, &mut DirectionalLight), With<Sun>>,
    cameras: Query<Entity, With<Camera>>,
    mut details: Query<(&Detail, &mut Visibility)>,
    far: Query<(Entity, Has<NotShadowCaster>), With<FarCaster>>,
    fresh: Query<(), Or<(Added<Detail>, Added<Sun>, Added<FarCaster>)>>,
) {
    if !settings.is_changed() && fresh.is_empty() {
        return;
    }
    let q = Quality::from_level(settings.quality);
    if shadow_map.size != q.shadow_map() {
        shadow_map.size = q.shadow_map();
    }
    for (e, mut light) in &mut suns {
        light.shadows_enabled = q.shadows();
        commands.entity(e).insert(
            CascadeShadowConfigBuilder {
                num_cascades: q.cascades(),
                maximum_distance: q.shadow_distance(),
                first_cascade_far_bound: 60.0,
                ..default()
            }
            .build(),
        );
    }
    for e in &cameras {
        let method = if q.soft_shadows() {
            ShadowFilteringMethod::Gaussian
        } else {
            ShadowFilteringMethod::Hardware2x2
        };
        commands.entity(e).insert((q.msaa(), method));
    }
    for (d, mut vis) in &mut details {
        let want = if d.0 <= q.level() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != want {
            *vis = want;
        }
    }
    for (e, has) in &far {
        match (q.far_shadows(), has) {
            (true, true) => {
                commands.entity(e).remove::<NotShadowCaster>();
            }
            (false, false) => {
                commands.entity(e).insert(NotShadowCaster);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_round_trip_and_cycle() {
        for q in ALL {
            assert_eq!(Quality::from_level(q.level()), q);
        }
        assert_eq!(Quality::Ultra.next(), Quality::Low);
        assert_eq!(Quality::from_level(200), Quality::Ultra);
    }

    #[test]
    fn higher_quality_never_costs_less() {
        for w in ALL.windows(2) {
            assert!(w[0].shadow_map() <= w[1].shadow_map());
            assert!(w[0].cascades() <= w[1].cascades());
            assert!(w[0].shadow_distance() <= w[1].shadow_distance());
        }
        assert!(!Quality::Low.shadows());
    }

    #[test]
    fn low_keeps_half_and_high_keeps_everything() {
        let n = 400;
        let shown = |lvl: u8| (0..n).filter(|i| detail_for(*i) <= lvl).count();
        assert_eq!(shown(0), n / 2);
        assert_eq!(shown(1), n * 3 / 4);
        assert_eq!(shown(2), n);
    }
}
