//! Options inside the game: the pause menu's Options button opens the same Options and Keybinds
//! screens as the main menu, on top of the game.

use bevy::{prelude::*, ui::FocusPolicy};

use crate::{
    menu::Screen,
    settings::Settings,
    style,
    ui::{Action, GameUi, UiAction, UiFonts},
};

#[derive(Resource, Default)]
pub struct GameOptions {
    pub open: bool,
    screen: Screen,
    rebinding: Option<u8>,
    gpu_note: String,
    /// Esc was used by the options this frame.
    pub escape_used: bool,
    /// Build the content again even if nothing else changed.
    fresh: bool,
}

#[derive(Component)]
pub struct OptionsOverlay;
#[derive(Component)]
pub struct OptionsContent;

/// Opens and closes the overlay, handles its buttons and builds its content.
pub fn options_system(
    mut commands: Commands,
    mut events: EventReader<UiAction>,
    mut opts: ResMut<GameOptions>,
    mut settings: ResMut<Settings>,
    keys: Res<ButtonInput<KeyCode>>,
    fonts: Res<UiFonts>,
    gpu: Res<crate::diag::GpuInfo>,
    windows: Query<&Window>,
    overlay: Query<Entity, With<OptionsOverlay>>,
    content: Query<Entity, With<OptionsContent>>,
    mut last: Local<Option<(Screen, Settings, Option<u8>, String)>>,
) {
    opts.escape_used = opts.open && keys.just_pressed(KeyCode::Escape);
    // A key being rebound is taken first, so Esc only cancels that.
    if opts.open && opts.rebinding.is_some() {
        let mut rebinding = opts.rebinding;
        crate::keybinds::capture_key(&keys, &mut rebinding, &mut settings);
        opts.rebinding = rebinding;
    } else if opts.open && keys.just_pressed(KeyCode::Escape) {
        // Esc goes back one screen, and closes the overlay from the first one.
        if opts.screen == Screen::Keys {
            opts.screen = Screen::Options;
        } else {
            opts.open = false;
        }
    }
    for UiAction(a) in events.read() {
        if matches!(a, Action::OpenOptions) {
            opts.open = true;
            opts.screen = Screen::Options;
            opts.rebinding = None;
            opts.fresh = true;
            continue;
        }
        if !opts.open {
            continue;
        }
        if crate::menu::apply_setting(a, &mut settings) {
            if matches!(a, Action::RebindReset) {
                opts.rebinding = None;
            }
            continue;
        }
        match *a {
            Action::MenuGo(Screen::Options) => {
                opts.screen = Screen::Options;
                opts.rebinding = None;
            }
            Action::MenuGo(Screen::Keys) => opts.screen = Screen::Keys,
            // "Back" on the first screen
            Action::MenuGo(_) => opts.open = false,
            Action::RebindStart(i) => opts.rebinding = Some(i),
            Action::GpuReport => {
                opts.gpu_note = crate::menu::gpu_report_note(&gpu, &settings, &windows)
            }
            _ => {}
        }
    }

    if !opts.open {
        for e in &overlay {
            commands.entity(e).despawn();
        }
        *last = None;
        return;
    }
    if overlay.is_empty() {
        commands.spawn((
            OptionsOverlay,
            GameUi,
            Interaction::default(),
            FocusPolicy::Block,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.05, 0.08, 0.7)),
            GlobalZIndex(70),
            children![(
                OptionsContent,
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                }
            )],
        ));
        opts.fresh = true;
        return; // the content is built next frame, when the overlay exists
    }
    let key = (
        opts.screen,
        settings.clone(),
        opts.rebinding,
        opts.gpu_note.clone(),
    );
    if last.as_ref() == Some(&key) && !opts.fresh {
        return;
    }
    *last = Some(key);
    opts.fresh = false;
    let Ok(content) = content.single() else {
        return;
    };
    let f = &*fonts;
    commands.entity(content).despawn_related::<Children>();
    commands
        .entity(content)
        .with_children(|root| match opts.screen {
            Screen::Keys => crate::keybinds::keys_screen(root, f, &settings, opts.rebinding),
            _ => crate::menu::options_screen(root, f, &settings, &gpu, &opts.gpu_note),
        });
    let _ = style::TEXT;
}

/// Leaving to the menu closes the overlay.
pub fn close_options(mut opts: ResMut<GameOptions>) {
    opts.open = false;
}
