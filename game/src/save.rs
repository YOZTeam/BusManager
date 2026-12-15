//! Game modes, saving/loading (JSON files in the user data folder) and the in-game pause menu.

use std::path::PathBuf;

use bevy::{prelude::*, ui::FocusPolicy};

use crate::{
    company::Company,
    ops::GameClock,
    osm::MapData,
    planner::Wp,
    sidebar::Missions,
    style,
    ui::{button, text, Action, BtnKind, UiAction, UiFonts},
    AppState, Economy,
};

// --- Game modes -------------------------------------------------------------------------------

pub use busmanager_sim::session::{sandbox_money, GameMode, Session};

// --- Save data --------------------------------------------------------------------------------

pub use busmanager_sim::lines::SavedWp;

/// How a planner waypoint is saved.
pub fn saved_wp(map: &MapData, w: &Wp) -> SavedWp {
    match *w {
        Wp::Stop(i) => {
            let p = map.stops[i].pos;
            SavedWp::Stop {
                idx: i,
                x: p.x,
                y: p.y,
            }
        }
        Wp::Via { pos, .. } => SavedWp::Via { x: pos.x, y: pos.y },
    }
}

pub use busmanager_sim::savegame::{LineSave, SaveData};

pub struct SaveInfo {
    pub path: PathBuf,
    pub data: SaveData,
    pub auto: bool,
}

fn saves_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("BusManager").join("saves"))
}

/// All saves, newest first.
pub fn list_saves() -> Vec<SaveInfo> {
    let Some(dir) = saves_dir() else {
        return vec![];
    };
    let mut v: Vec<SaveInfo> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension()? != "json" {
                return None;
            }
            let data: SaveData =
                serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
            let auto = path.file_stem()? == "autosave";
            Some(SaveInfo { path, data, auto })
        })
        .collect();
    v.sort_by_key(|s| std::cmp::Reverse(s.data.saved_at));
    v
}

pub fn delete_save(path: &std::path::Path) {
    // only ever touch files inside the saves folder
    if let Some(dir) = saves_dir() {
        if path.starts_with(dir) {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub fn write_save(data: &SaveData, auto: bool) -> Result<(), String> {
    let dir = saves_dir().ok_or("no user data folder")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = if auto {
        "autosave.json".to_string()
    } else {
        format!("save_{}.json", data.saved_at)
    };
    let text = serde_json::to_string(data).map_err(|e| e.to_string())?;
    // write to a temp file first so a crash never leaves a half-written save
    let tmp = dir.join(format!("{name}.tmp"));
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join(name)).map_err(|e| e.to_string())
}

pub fn collect(world: &World) -> Option<SaveData> {
    let company = world.get_resource::<Company>()?;
    let missions = world.get_resource::<Missions>()?;
    let extras = busmanager_sim::savegame::Extras {
        signature: if company.signature.is_empty() {
            Vec::new()
        } else {
            crate::liveries::encode(&crate::liveries::Livery {
                id: 0,
                name: String::new(),
                px: company.signature.clone(),
            })
        },
        missions_done: missions.done,
        missions_open: world.get_resource::<crate::ui::MissionsOpen>().map(|m| m.0),
        stop_names: world
            .get_resource::<crate::stopcard::StopCard>()
            .map(|c| {
                let mut v: Vec<_> = c.renames.iter().map(|(i, n)| (*i, n.clone())).collect();
                v.sort();
                v
            })
            .unwrap_or_default(),
        lost_lines: world
            .get_resource::<LostLines>()
            .map(|l| l.0.clone())
            .unwrap_or_default(),
    };
    busmanager_sim::savegame::collect(world, extras)
}

// --- Loading ----------------------------------------------------------------------------------

/// Lines whose roads are not on the loaded map yet (for example a tile is still downloading).
/// They are kept and saved again, and rebuilt on the next load, instead of being lost.
#[derive(Resource, Default)]
pub struct LostLines(pub Vec<LineSave>);

#[derive(Resource, Default)]
pub struct PendingLoad(pub Option<SaveData>);

/// Applies a pending save right after `init_game` has created a fresh game.
pub fn apply_pending_load(world: &mut World) {
    let Some(data) = world.resource_mut::<PendingLoad>().0.take() else {
        return;
    };
    let left = busmanager_sim::savegame::restore(world, &data);
    world.insert_resource(LostLines(left.lost));
    if let Some(mut c) = world.get_resource_mut::<crate::stopcard::StopCard>() {
        c.renames = left.names;
        c.edit = None;
    }
    if let (Some(open), Some(mut m)) = (
        data.missions_open,
        world.get_resource_mut::<crate::ui::MissionsOpen>(),
    ) {
        m.0 = open;
    }
    if let Some(mut m) = world.get_resource_mut::<Missions>() {
        // Saves from before the depot builder have two fewer onboarding missions.
        m.done = data.missions_done
            + if data.stands.is_none() { 2 } else { 0 }
            // The "required rooms" mission was added as the third mission.
            + if data.placed.is_none() && data.missions_done >= 2 { 1 } else { 0 };
    }
}

// --- Saving while playing -------------------------------------------------------------------

#[derive(Resource, Default)]
pub struct SaveRequest(pub bool);

#[derive(Resource, Default)]
pub struct AutosaveDay(pub u64);

/// Handles "Save game" and the once-a-day autosave.
pub fn save_system(world: &mut World) {
    let manual = std::mem::take(&mut world.resource_mut::<SaveRequest>().0);
    let day = world
        .get_resource::<GameClock>()
        .map(|c| c.last_day)
        .unwrap_or(0);
    let auto = day > world.resource::<AutosaveDay>().0;
    if !manual && !auto {
        return;
    }
    world.resource_mut::<AutosaveDay>().0 = day;
    let Some(data) = collect(world) else { return };
    let res = write_save(&data, !manual);
    if manual {
        let real = world.resource::<Time<Real>>().elapsed_secs_f64();
        if let Some(mut eco) = world.get_resource_mut::<Economy>() {
            eco.msg = match res {
                Ok(()) => "Game saved".into(),
                Err(e) => format!("Could not save: {e}"),
            };
            eco.msg_until = real + 4.0;
        }
    }
}

/// Autosave when leaving to the main menu.
pub fn save_on_exit(world: &mut World) {
    if let Some(data) = collect(world) {
        let _ = write_save(&data, true);
    }
}

pub fn reset_autosave(mut d: ResMut<AutosaveDay>, clock: Res<GameClock>) {
    d.0 = clock.last_day;
}

// --- Pause menu -------------------------------------------------------------------------------

#[derive(Resource, Default)]
pub struct Pause {
    pub open: bool,
    was_paused: bool,
}

#[derive(Component)]
pub struct PauseModal;

/// What else may be using the Escape key right now.
#[derive(bevy::ecs::system::SystemParam)]
pub struct PauseBusy<'w> {
    tool: Res<'w, crate::Tool>,
    card: Res<'w, crate::stopcard::StopCard>,
    search: Res<'w, crate::planner::Search>,
    ext: Res<'w, crate::extdepot::ExtDepots>,
    inside: Res<'w, crate::extin::ExtIn>,
    studio: Res<'w, crate::studio::Studio>,
    pub options: Res<'w, crate::gameopts::GameOptions>,
}

impl PauseBusy<'_> {
    fn is_free(&self) -> bool {
        *self.tool == crate::Tool::Idle
            && self.card.open.is_none()
            && !self.search.focus
            && !self.ext.placing
            && self.ext.renaming.is_none()
            && self.inside.open.is_none()
            && !self.studio.is_open()
            && !self.options.open
    }
}

pub fn pause_system(
    mut commands: Commands,
    mut events: EventReader<UiAction>,
    mut pause: ResMut<Pause>,
    mut vtime: ResMut<Time<Virtual>>,
    mut save: ResMut<SaveRequest>,
    mut next: ResMut<NextState<AppState>>,
    fonts: Res<UiFonts>,
    modal: Query<Entity, With<PauseModal>>,
    keys: Res<ButtonInput<KeyCode>>,
    busy: PauseBusy,
) {
    let mut toggle = false;
    // Escape opens the menu, and closes it again. Other things that use Escape come first.
    if keys.just_pressed(KeyCode::Escape)
        && !busy.options.escape_used
        && (pause.open || busy.is_free())
    {
        toggle = true;
    }
    for UiAction(a) in events.read() {
        match a {
            Action::Menu => toggle = !pause.open,
            Action::ResumeGame => toggle = pause.open,
            Action::SaveGame => save.0 = true,
            Action::ToMenu => {
                pause.open = false;
                if pause.was_paused {
                    vtime.pause();
                } else {
                    vtime.unpause();
                }
                next.set(AppState::Menu);
            }
            _ => {}
        }
    }
    if toggle {
        pause.open = !pause.open;
        if pause.open {
            pause.was_paused = vtime.is_paused();
            vtime.pause();
        } else if !pause.was_paused {
            vtime.unpause();
        }
    }
    let present = !modal.is_empty();
    if pause.open && !present {
        spawn_modal(&mut commands, &fonts);
    } else if !pause.open && present {
        for e in &modal {
            commands.entity(e).despawn();
        }
    }
}

fn spawn_modal(commands: &mut Commands, f: &UiFonts) {
    commands.spawn((
        PauseModal,
        crate::ui::GameUi,
        Interaction::default(),
        FocusPolicy::Block,
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
        GlobalZIndex(60),
        children![(
            Node {
                width: Val::Px(340.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Stretch,
                row_gap: Val::Px(10.0),
                padding: UiRect::all(Val::Px(22.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(style::PANEL_SOLID),
            style::panel_shadow(),
            BorderColor(style::PANEL_BORDER),
            BorderRadius::all(Val::Px(14.0)),
            children![
                text(f, true, 24.0, style::TEXT, "Paused"),
                button(f, "Resume", Action::ResumeGame, BtnKind::Primary),
                button(f, "Save game", Action::SaveGame, BtnKind::Normal),
                button(f, "Options", Action::OpenOptions, BtnKind::Normal),
                button(f, "Save and quit to main menu", Action::ToMenu, BtnKind::Normal),
                text(
                    f,
                    false,
                    12.0,
                    style::MUTED,
                    "The game also saves by itself every morning and when you leave to the menu. Buses on the road return to the depot when a save is loaded."
                ),
            ]
        )],
    ));
}

pub fn close_pause(mut pause: ResMut<Pause>) {
    pause.open = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_differ() {
        assert!(GameMode::Casual.start_money() > GameMode::Realistic.start_money());
        assert_eq!(GameMode::Sandbox.wage_factor(), 0.0);
        let s = serde_json::to_string(&GameMode::Sandbox).unwrap();
        assert_eq!(
            serde_json::from_str::<GameMode>(&s).unwrap(),
            GameMode::Sandbox
        );
    }

    #[test]
    fn older_saves_without_panel_state_still_parse() {
        let d: Option<bool> = serde_json::from_str("null").unwrap();
        assert_eq!(d, None);
        #[derive(serde::Deserialize)]
        struct S {
            #[serde(default)]
            missions_open: Option<bool>,
        }
        let s: S = serde_json::from_str("{}").unwrap();
        assert_eq!(s.missions_open, None);
        let s: S = serde_json::from_str("{\"missions_open\":false}").unwrap();
        assert_eq!(s.missions_open, Some(false));
    }

    #[test]
    fn waypoints_roundtrip() {
        let w = vec![
            SavedWp::Stop {
                idx: 3,
                x: 1.5,
                y: -2.0,
            },
            SavedWp::Via { x: 10.0, y: 4.0 },
        ];
        let s = serde_json::to_string(&w).unwrap();
        let back: Vec<SavedWp> = serde_json::from_str(&s).unwrap();
        assert!(matches!(back[0], SavedWp::Stop { idx: 3, .. }));
        assert!(matches!(back[1], SavedWp::Via { .. }));
    }
}
