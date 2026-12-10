//! Rebindable keys (Options > Keybinds). The choices are saved in the settings file.

use bevy::{input::keyboard::KeyCode, prelude::*};

use crate::{
    menu::Screen,
    settings::Settings,
    style,
    ui::{button, text, Action, BtnKind, UiFonts},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bind {
    Pause,
    Speed1,
    Speed2,
    Speed3,
    SwitchView,
    NewLine,
    Station,
    Finish,
    Cancel,
    Undo,
    Up,
    Down,
    Left,
    Right,
}

impl Bind {
    pub const ALL: [Bind; 14] = [
        Bind::Pause,
        Bind::Speed1,
        Bind::Speed2,
        Bind::Speed3,
        Bind::SwitchView,
        Bind::NewLine,
        Bind::Station,
        Bind::Finish,
        Bind::Cancel,
        Bind::Undo,
        Bind::Up,
        Bind::Down,
        Bind::Left,
        Bind::Right,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Bind::Pause => "pause",
            Bind::Speed1 => "speed1",
            Bind::Speed2 => "speed2",
            Bind::Speed3 => "speed3",
            Bind::SwitchView => "view",
            Bind::NewLine => "new_line",
            Bind::Station => "station",
            Bind::Finish => "finish",
            Bind::Cancel => "cancel",
            Bind::Undo => "undo",
            Bind::Up => "up",
            Bind::Down => "down",
            Bind::Left => "left",
            Bind::Right => "right",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Bind::Pause => "Pause",
            Bind::Speed1 => "Speed x1",
            Bind::Speed2 => "Speed x2",
            Bind::Speed3 => "Speed x3",
            Bind::SwitchView => "Depot / map",
            Bind::NewLine => "New line",
            Bind::Station => "Place a station",
            Bind::Finish => "Finish the line",
            Bind::Cancel => "Cancel / close",
            Bind::Undo => "Undo last point",
            Bind::Up => "Move the view up",
            Bind::Down => "Move the view down",
            Bind::Left => "Move the view left",
            Bind::Right => "Move the view right",
        }
    }

    pub fn default_key(self) -> KeyCode {
        match self {
            Bind::Pause => KeyCode::Space,
            Bind::Speed1 => KeyCode::Digit1,
            Bind::Speed2 => KeyCode::Digit2,
            Bind::Speed3 => KeyCode::Digit3,
            Bind::SwitchView => KeyCode::Tab,
            Bind::NewLine => KeyCode::KeyN,
            Bind::Station => KeyCode::KeyB,
            Bind::Finish => KeyCode::Enter,
            Bind::Cancel => KeyCode::Escape,
            Bind::Undo => KeyCode::Backspace,
            Bind::Up => KeyCode::KeyW,
            Bind::Down => KeyCode::KeyS,
            Bind::Left => KeyCode::KeyA,
            Bind::Right => KeyCode::KeyD,
        }
    }
}

/// Every key that can be chosen.
pub const KEYS: &[KeyCode] = &[
    KeyCode::KeyA,
    KeyCode::KeyB,
    KeyCode::KeyC,
    KeyCode::KeyD,
    KeyCode::KeyE,
    KeyCode::KeyF,
    KeyCode::KeyG,
    KeyCode::KeyH,
    KeyCode::KeyI,
    KeyCode::KeyJ,
    KeyCode::KeyK,
    KeyCode::KeyL,
    KeyCode::KeyM,
    KeyCode::KeyN,
    KeyCode::KeyO,
    KeyCode::KeyP,
    KeyCode::KeyQ,
    KeyCode::KeyR,
    KeyCode::KeyS,
    KeyCode::KeyT,
    KeyCode::KeyU,
    KeyCode::KeyV,
    KeyCode::KeyW,
    KeyCode::KeyX,
    KeyCode::KeyY,
    KeyCode::KeyZ,
    KeyCode::Digit0,
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
    KeyCode::Space,
    KeyCode::Tab,
    KeyCode::Enter,
    KeyCode::Backspace,
    KeyCode::Escape,
    KeyCode::Delete,
    KeyCode::Insert,
    KeyCode::Home,
    KeyCode::End,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::ArrowUp,
    KeyCode::ArrowDown,
    KeyCode::ArrowLeft,
    KeyCode::ArrowRight,
    KeyCode::F1,
    KeyCode::F2,
    KeyCode::F3,
    KeyCode::F4,
    KeyCode::F5,
    KeyCode::F6,
    KeyCode::F7,
    KeyCode::F8,
    KeyCode::F9,
    KeyCode::F10,
    KeyCode::F11,
    KeyCode::F12,
    KeyCode::Comma,
    KeyCode::Period,
    KeyCode::Slash,
    KeyCode::Semicolon,
    KeyCode::Quote,
    KeyCode::Minus,
    KeyCode::Equal,
    KeyCode::BracketLeft,
    KeyCode::BracketRight,
    KeyCode::Backslash,
    KeyCode::Backquote,
    KeyCode::Numpad0,
    KeyCode::Numpad1,
    KeyCode::Numpad2,
    KeyCode::Numpad3,
    KeyCode::Numpad4,
    KeyCode::Numpad5,
    KeyCode::Numpad6,
    KeyCode::Numpad7,
    KeyCode::Numpad8,
    KeyCode::Numpad9,
];

/// Name stored in the settings file.
fn code_name(k: KeyCode) -> String {
    format!("{k:?}")
}

fn parse(name: &str) -> Option<KeyCode> {
    KEYS.iter().copied().find(|k| code_name(*k) == name)
}

/// What the player sees on the button.
pub fn key_label(k: KeyCode) -> String {
    let n = code_name(k);
    if let Some(l) = n.strip_prefix("Key") {
        return l.to_string();
    }
    if let Some(d) = n.strip_prefix("Digit") {
        return d.to_string();
    }
    match k {
        KeyCode::ArrowUp => "↑".into(),
        KeyCode::ArrowDown => "↓".into(),
        KeyCode::ArrowLeft => "←".into(),
        KeyCode::ArrowRight => "→".into(),
        KeyCode::Escape => "Esc".into(),
        KeyCode::Backquote => "`".into(),
        KeyCode::Comma => ",".into(),
        KeyCode::Period => ".".into(),
        KeyCode::Slash => "/".into(),
        KeyCode::Semicolon => ";".into(),
        KeyCode::Quote => "'".into(),
        KeyCode::Minus => "-".into(),
        KeyCode::Equal => "=".into(),
        KeyCode::BracketLeft => "[".into(),
        KeyCode::BracketRight => "]".into(),
        KeyCode::Backslash => "\\".into(),
        _ => n,
    }
}

impl Settings {
    /// The key chosen for `b`.
    pub fn key(&self, b: Bind) -> KeyCode {
        self.keybinds
            .get(b.id())
            .and_then(|n| parse(n))
            .unwrap_or_else(|| b.default_key())
    }

    /// Gives `b` the key `k`. If another action had that key it gets the old key of `b` (swap),
    /// so no key ever does two things.
    pub fn rebind(&mut self, b: Bind, k: KeyCode) {
        let old = self.key(b);
        for other in Bind::ALL {
            if other != b && self.key(other) == k {
                self.keybinds.insert(other.id().to_string(), code_name(old));
            }
        }
        self.keybinds.insert(b.id().to_string(), code_name(k));
        self.keybinds.retain(|id, name| {
            Bind::ALL
                .iter()
                .find(|b| b.id() == id)
                .is_some_and(|b| code_name(b.default_key()) != *name)
        });
    }

    pub fn reset_keys(&mut self) {
        self.keybinds.clear();
    }
}

/// Options > Keybinds.
pub fn keys_screen(
    root: &mut ChildSpawnerCommands,
    f: &UiFonts,
    s: &Settings,
    capturing: Option<u8>,
) {
    crate::menu::panel_screen(root, f, "Keybinds", 820.0, Screen::Options, |p| {
        p.spawn(text(
            f,
            false,
            12.0,
            style::MUTED,
            "Click a key, then press the new one. Esc cancels. The arrow keys always move the view too.",
        ));
        p.spawn(Node {
            column_gap: Val::Px(14.0),
            ..default()
        })
        .with_children(|cols| {
            for chunk in Bind::ALL.chunks(7) {
                cols.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    flex_grow: 1.0,
                    flex_basis: Val::Px(0.0),
                    ..default()
                })
                .with_children(|col| {
                    for b in chunk {
                        let idx = Bind::ALL.iter().position(|x| x == b).unwrap_or(0) as u8;
                        let waiting = capturing == Some(idx);
                        col.spawn((
                            Node {
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                ..default()
                            },
                            BackgroundColor(style::BTN),
                            BorderColor(style::PANEL_BORDER),
                            BorderRadius::all(Val::Px(10.0)),
                        ))
                        .with_children(|r| {
                            r.spawn(text(f, true, 14.0, style::TEXT, b.label()));
                            r.spawn(button(
                                f,
                                if waiting {
                                    "Press a key...".to_string()
                                } else {
                                    key_label(s.key(*b))
                                },
                                Action::RebindStart(idx),
                                if waiting {
                                    BtnKind::Primary
                                } else {
                                    BtnKind::Small
                                },
                            ));
                        });
                    }
                });
            }
        });
        p.spawn(Node {
            justify_content: JustifyContent::FlexEnd,
            ..default()
        })
        .with_children(|r| {
            r.spawn(button(
                f,
                "Reset to defaults",
                Action::RebindReset,
                BtnKind::Small,
            ));
        });
    });
}

/// Waits for the next key press while a bind is being changed.
pub fn capture(
    keys: Res<ButtonInput<KeyCode>>,
    mut menu: ResMut<crate::menu::Menu>,
    mut settings: ResMut<Settings>,
) {
    capture_key(&keys, &mut menu.rebinding, &mut settings);
}

/// Waits for the key that goes with the action being rebound (Esc cancels).
pub fn capture_key(
    keys: &ButtonInput<KeyCode>,
    rebinding: &mut Option<u8>,
    settings: &mut Settings,
) {
    let Some(idx) = *rebinding else { return };
    let Some(&key) = KEYS.iter().find(|k| keys.just_pressed(**k)) else {
        return;
    };
    *rebinding = None;
    if key != KeyCode::Escape {
        if let Some(b) = Bind::ALL.get(idx as usize) {
            settings.rebind(*b, key);
            settings.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_all_different() {
        for a in Bind::ALL {
            for b in Bind::ALL {
                if a != b {
                    assert_ne!(a.default_key(), b.default_key(), "{a:?} / {b:?}");
                }
            }
        }
    }

    #[test]
    fn every_default_can_be_saved_and_read_back() {
        for b in Bind::ALL {
            assert_eq!(parse(&code_name(b.default_key())), Some(b.default_key()));
        }
    }

    #[test]
    fn rebinding_swaps_with_the_key_that_was_taken() {
        let mut s = Settings::default();
        s.rebind(Bind::Pause, KeyCode::KeyN);
        assert_eq!(s.key(Bind::Pause), KeyCode::KeyN);
        // N used to be "New line": it now has Pause's old key.
        assert_eq!(s.key(Bind::NewLine), KeyCode::Space);
        let mut seen = std::collections::HashSet::new();
        for b in Bind::ALL {
            assert!(seen.insert(s.key(b)), "{b:?} shares its key");
        }
    }

    #[test]
    fn going_back_to_the_default_leaves_no_override() {
        let mut s = Settings::default();
        s.rebind(Bind::Pause, KeyCode::KeyP);
        s.rebind(Bind::Pause, KeyCode::Space);
        assert!(s.keybinds.is_empty());
        s.rebind(Bind::Up, KeyCode::KeyI);
        s.reset_keys();
        assert_eq!(s.key(Bind::Up), KeyCode::KeyW);
    }

    #[test]
    fn labels_are_short() {
        assert_eq!(key_label(KeyCode::KeyW), "W");
        assert_eq!(key_label(KeyCode::Digit3), "3");
        assert_eq!(key_label(KeyCode::ArrowUp), "↑");
        assert_eq!(key_label(KeyCode::Space), "Space");
    }
}
