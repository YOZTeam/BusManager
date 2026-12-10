//! The loading screen: shown from the moment a game is started or loaded (the city download), through
//! the building of the 3D world, until the game is ready to play.
//!
//! Building the world takes one long frame, so the screen is drawn first: when the map is ready the
//! state change waits a few frames (`Phase::Handover`), and the screen stays until a few frames after
//! the change (`Phase::Build`).

use bevy::prelude::*;

use crate::{
    net, style,
    ui::{text, UiFonts},
    AppState,
};

const HANDOVER_FRAMES: u8 = 3;
const BUILD_FRAMES: u8 = 4;
/// The screen stays at least this long, so it does not flash when everything is fast.
const MIN_SECONDS: f32 = 0.8;
const TIP_SECONDS: f32 = 5.0;

const TIPS: [&str; 8] = [
    "Tip: a bus stop has no passengers unless a line passes through it.",
    "Tip: press Space to pause, and use the speed buttons to run a day faster.",
    "Tip: buses wear out. Repair them in the depot before a part breaks.",
    "Tip: upgrade your stops so more passengers wait for your lines.",
    "Tip: order parts in the storage room; the delivery van brings them to the depot.",
    "Tip: ticket inspectors catch riders without a ticket, but they cost wages.",
    "Tip: your saves and liveries are yours; nothing is uploaded unless you choose.",
    "Tip: research opens new tiles of the map, and more depots.",
];

#[derive(Default, PartialEq, Clone, Copy, Debug)]
enum Phase {
    #[default]
    Idle,
    /// The map is being downloaded or read.
    Fetch,
    /// The map is here; the screen is drawn before the world is built.
    Handover(u8),
    /// The world was built; the screen goes away after a few frames.
    Build(u8),
}

#[derive(Resource, Default)]
pub struct Loading {
    phase: Phase,
    label: String,
    since: f32,
}

impl Loading {
    /// The screen appears (the city starts downloading).
    pub fn begin(&mut self, label: impl Into<String>, now: f32) {
        if self.phase == Phase::Idle {
            self.since = now;
        }
        self.label = label.into();
        if matches!(self.phase, Phase::Idle | Phase::Build(_)) {
            self.phase = Phase::Fetch;
        }
    }

    /// The map is ready: the game starts after the screen was drawn.
    pub fn ready(&mut self, label: Option<&str>, now: f32) {
        if self.phase == Phase::Idle {
            self.since = now;
        }
        if let Some(l) = label {
            if self.label.is_empty() {
                self.label = l.to_string();
            }
        }
        self.phase = Phase::Handover(HANDOVER_FRAMES);
    }

    /// Loading failed or was cancelled.
    pub fn cancel(&mut self) {
        self.phase = Phase::Idle;
    }

    pub fn fetching(&self) -> bool {
        self.phase == Phase::Fetch
    }

    pub fn active(&self) -> bool {
        self.phase != Phase::Idle
    }
}

#[derive(Component)]
struct LoadingScreen;
#[derive(Component)]
struct LoadFill;
#[derive(Component)]
struct LoadText;
#[derive(Component)]
struct LoadTitle;
#[derive(Component)]
struct LoadTip;

pub struct LoadingPlugin;

impl Plugin for LoadingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Loading>()
            .add_systems(Update, (loading_flow, loading_ui).chain());
    }
}

/// Moves through the phases; changes the app state at the right moment.
fn loading_flow(
    mut loading: ResMut<Loading>,
    mut next: ResMut<NextState<AppState>>,
    state: Res<State<AppState>>,
    real: Res<Time<Real>>,
) {
    let now = real.elapsed_secs();
    match loading.phase {
        Phase::Handover(0) => {
            // The same state again also rebuilds the world (new tiles are opened this way).
            next.set(AppState::Playing);
            loading.phase = Phase::Build(0);
        }
        Phase::Handover(n) => loading.phase = Phase::Handover(n - 1),
        Phase::Build(n) if *state.get() == AppState::Playing => {
            if n >= BUILD_FRAMES && now - loading.since >= MIN_SECONDS {
                loading.phase = Phase::Idle;
            } else {
                loading.phase = Phase::Build(n + 1);
            }
        }
        _ => {}
    }
}

fn loading_ui(
    mut commands: Commands,
    loading: Res<Loading>,
    fonts: Res<UiFonts>,
    real: Res<Time<Real>>,
    screen: Query<Entity, With<LoadingScreen>>,
    mut fill: Query<&mut Node, With<LoadFill>>,
    mut line: Query<&mut Text, (With<LoadText>, Without<LoadTitle>, Without<LoadTip>)>,
    mut title: Query<&mut Text, (With<LoadTitle>, Without<LoadText>, Without<LoadTip>)>,
    mut tip: Query<&mut Text, (With<LoadTip>, Without<LoadText>, Without<LoadTitle>)>,
) {
    if !loading.active() {
        for e in &screen {
            commands.entity(e).despawn();
        }
        return;
    }
    if screen.is_empty() {
        spawn_screen(&mut commands, &fonts);
        return;
    }
    let (fraction, status) = match loading.phase {
        Phase::Fetch => net::progress(),
        Phase::Handover(_) => (0.97, "Building the city".to_string()),
        _ => (1.0, "Almost there".to_string()),
    };
    for mut n in &mut fill {
        n.width = Val::Percent(fraction * 100.0);
    }
    for mut t in &mut line {
        t.0 = crate::i18n::tr(&status);
    }
    for mut t in &mut title {
        t.0 = crate::i18n::tr(&loading.label);
    }
    let i = (real.elapsed_secs() / TIP_SECONDS) as usize % TIPS.len();
    for mut t in &mut tip {
        let s = crate::i18n::tr(TIPS[i]);
        if t.0 != s {
            t.0 = s;
        }
    }
}

fn spawn_screen(commands: &mut Commands, f: &UiFonts) {
    commands.spawn((
        LoadingScreen,
        Interaction::default(),
        bevy::ui::FocusPolicy::Block,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            row_gap: Val::Px(14.0),
            ..default()
        },
        BackgroundColor(Color::srgb(0.07, 0.11, 0.13)),
        GlobalZIndex(1000),
        children![
            text(f, true, 40.0, style::TEXT, "Bus Manager"),
            (LoadTitle, text(f, true, 22.0, style::ACCENT, "Loading")),
            (
                Node {
                    width: Val::Px(460.0),
                    height: Val::Px(16.0),
                    margin: UiRect::vertical(Val::Px(6.0)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(style::INPUT),
                BorderRadius::all(Val::Px(8.0)),
                children![(
                    LoadFill,
                    Node {
                        width: Val::Percent(0.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(style::ACCENT),
                    BorderRadius::all(Val::Px(8.0)),
                )]
            ),
            (LoadText, text(f, false, 14.0, style::MUTED, "")),
            (
                Node {
                    margin: UiRect::top(Val::Px(40.0)),
                    max_width: Val::Px(560.0),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                children![(LoadTip, text(f, false, 14.0, style::MUTED, TIPS[0]))]
            ),
        ],
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_waits_before_the_world_is_built() {
        let mut l = Loading::default();
        assert!(!l.active());
        l.begin("Loading Paris", 0.0);
        assert!(l.fetching());
        l.ready(None, 1.0);
        assert_eq!(l.phase, Phase::Handover(HANDOVER_FRAMES));
        assert!(l.active());
    }

    #[test]
    fn cancel_removes_the_screen() {
        let mut l = Loading::default();
        l.begin("Loading", 0.0);
        l.cancel();
        assert!(!l.active());
    }

    #[test]
    fn starting_again_during_the_build_goes_back_to_fetching() {
        let mut l = Loading::default();
        l.phase = Phase::Build(2);
        l.begin("Loading", 5.0);
        assert!(l.fetching());
    }
}
