//! The paint studio: a small pixel editor for bus liveries, plus PNG/JPG import.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageSampler, ImageSamplerDescriptor},
    input::keyboard::{Key, KeyboardInput},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    ui::{FocusPolicy, RelativeCursorPosition},
};

use crate::commands::{GameCommand, LocalPlayer};
use crate::{
    bus_menu::BuyState,
    company::Company,
    liveries::{self, Liveries, Livery, Rgba, H, W},
    style,
    ui::{button, text, Action, BtnKind, GameUi, UiAction, UiFonts},
};
use busmanager_proto::Command;

const ZOOM: f32 = 2.0;
const UNDO_MAX: usize = 24;
const NAME_MAX: usize = 18;

pub const PALETTE: [Rgba; 24] = [
    [255, 255, 255, 255],
    [214, 218, 224, 255],
    [128, 136, 148, 255],
    [60, 66, 78, 255],
    [20, 22, 28, 255],
    [226, 71, 92, 255],
    [200, 30, 37, 255],
    [128, 24, 40, 255],
    [242, 154, 46, 255],
    [224, 106, 31, 255],
    [255, 205, 60, 255],
    [250, 232, 120, 255],
    [140, 205, 80, 255],
    [61, 184, 104, 255],
    [18, 130, 90, 255],
    [18, 154, 140, 255],
    [100, 200, 230, 255],
    [63, 162, 224, 255],
    [32, 90, 190, 255],
    [24, 48, 110, 255],
    [138, 92, 214, 255],
    [142, 42, 180, 255],
    [230, 130, 190, 255],
    [140, 90, 58, 255],
];

const TOOLS: [&str; 8] = [
    "Pencil",
    "Line",
    "Box",
    "Filled box",
    "Circle",
    "Filled circle",
    "Fill",
    "Eraser",
];

#[derive(Default, PartialEq, Clone, Copy)]
enum Focus {
    #[default]
    None,
    Name,
    Path,
}

#[derive(Resource, Default)]
pub struct Studio {
    open: bool,
    /// Drawing the company signature instead of a livery.
    signature: bool,
    id: u8,
    name: String,
    px: Vec<u8>,
    undo: Vec<Vec<u8>>,
    tool: u8,
    color: u8,
    size: u8,
    focus: Focus,
    path: String,
    message: String,
    error: bool,
    canvas: Option<Handle<Image>>,
    /// Drawing in progress: picture before the stroke and the stroke's start.
    stroke: Option<(Vec<u8>, (i32, i32), (i32, i32))>,
    /// Bumped whenever the window has to be rebuilt.
    version: u32,
    dirty: bool,
}

impl Studio {
    fn color(&self) -> Rgba {
        PALETTE[(self.color as usize).min(PALETTE.len() - 1)]
    }
    fn brush(&self) -> i32 {
        [1, 2, 4, 8][(self.size as usize).min(3)]
    }
    fn push_undo(&mut self) {
        self.undo.push(self.px.clone());
        if self.undo.len() > UNDO_MAX {
            self.undo.remove(0);
        }
    }
    fn note(&mut self, msg: &str, error: bool) {
        self.message = msg.to_string();
        self.error = error;
        self.version += 1;
    }
}

#[derive(Component)]
pub struct StudioRoot;

impl Studio {
    pub fn is_open(&self) -> bool {
        self.open
    }
}
#[derive(Component)]
pub struct StudioCanvas;

/// A canvas-sized texture (nearest sampling for the editor, smooth for display).
pub fn canvas_image(images: &mut Assets<Image>, px: &[u8], smooth: bool) -> Handle<Image> {
    let mut img = Image::new(
        Extent3d {
            width: W as u32,
            height: H as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        px.to_vec(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    img.sampler = ImageSampler::Descriptor(if smooth {
        ImageSamplerDescriptor::linear()
    } else {
        ImageSamplerDescriptor::nearest()
    });
    images.add(img)
}

/// Decodes a PNG/JPG file into canvas pixels.
fn import(path: &str) -> Result<Vec<u8>, String> {
    let path = path.trim().trim_matches('"').trim_matches('\'');
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    let ext = match ext.as_str() {
        "png" => "png",
        "jpg" | "jpeg" => "jpg",
        _ => return Err("Use a PNG or JPG file".into()),
    };
    let meta = std::fs::metadata(path).map_err(|_| "File not found".to_string())?;
    if meta.len() > 8 * 1024 * 1024 {
        return Err("The picture is bigger than 8 MB".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let img = crate::company::decode(&bytes, ext).map_err(|_| "Could not read that picture")?;
    let (w, h) = (img.width() as usize, img.height() as usize);
    let data = img.data.as_ref().ok_or("Could not read that picture")?;
    match img.texture_descriptor.format {
        TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm => Ok(liveries::fit(data, w, h)),
        _ => Err("That picture format is not supported".into()),
    }
}

pub fn actions(
    mut events: EventReader<UiAction>,
    mut s: ResMut<Studio>,
    mut lv: ResMut<Liveries>,
    mut buy: ResMut<BuyState>,
    mut images: ResMut<Assets<Image>>,
    company: Res<Company>,
    me: Res<LocalPlayer>,
    mut out: EventWriter<GameCommand>,
) {
    let mut queue: Vec<Action> = events.read().map(|e| e.0).collect();
    queue.reverse();
    while let Some(a) = queue.pop() {
        match a {
            Action::SignatureOpen => {
                s.open = true;
                s.signature = true;
                s.id = 0;
                s.name.clear();
                s.px = if company.signature.is_empty() {
                    vec![0; W * H * 4]
                } else {
                    company.signature.clone()
                };
                s.undo.clear();
                s.tool = 0;
                s.size = 1;
                s.color = 19;
                s.focus = Focus::None;
                s.message.clear();
                s.stroke = None;
                s.canvas = Some(canvas_image(&mut images, &s.px, false));
                s.version += 1;
            }
            // Choosing the drawn signature when there is none yet: draw one first. The choice itself
            // is a command (see `commands`).
            Action::SignatureMode(1) if company.signature.is_empty() => {
                queue.push(Action::SignatureOpen);
            }
            Action::StudioSave if s.signature => match busmanager_proto::rle_encode(&s.px) {
                Some(runs) => {
                    out.write(GameCommand {
                        remote: false,
                        player: me.0,
                        command: Command::SetSignature { runs },
                    });
                    s.open = false;
                    s.version += 1;
                }
                None => {
                    s.message = "The signature is too detailed, draw it a bit simpler".into();
                    s.version += 1;
                }
            },
            Action::StudioDelete if s.signature => {
                out.write(GameCommand {
                    remote: false,
                    player: me.0,
                    command: Command::ClearSignature,
                });
                s.open = false;
                s.version += 1;
            }
            Action::StudioOpen(id) => {
                s.signature = false;
                let l = lv.get(id).cloned().unwrap_or_else(|| Livery::blank(0, ""));
                s.open = true;
                s.id = l.id;
                s.name = l.name;
                s.px = l.px;
                s.undo.clear();
                s.tool = 0;
                s.size = 1;
                s.focus = Focus::None;
                s.message.clear();
                s.stroke = None;
                s.canvas = Some(canvas_image(&mut images, &s.px, false));
                s.version += 1;
            }
            Action::StudioClose => {
                s.open = false;
                s.version += 1;
            }
            Action::StudioTool(t) => {
                s.tool = t;
                s.version += 1;
            }
            Action::StudioColor(c) => {
                s.color = c;
                if s.tool == 7 {
                    s.tool = 0;
                }
                s.version += 1;
            }
            Action::StudioSize(z) => {
                s.size = z;
                s.version += 1;
            }
            Action::StudioUndo => {
                if let Some(p) = s.undo.pop() {
                    s.px = p;
                    s.dirty = true;
                }
            }
            Action::StudioClear => {
                s.push_undo();
                s.px = vec![0; W * H * 4];
                s.dirty = true;
            }
            Action::StudioNameFocus => {
                s.focus = Focus::Name;
                s.version += 1;
            }
            Action::StudioPathFocus => {
                s.focus = Focus::Path;
                s.version += 1;
            }
            Action::StudioImport => match import(&s.path) {
                Ok(px) => {
                    s.push_undo();
                    s.px = px;
                    s.dirty = true;
                    s.note("Picture imported. Touch it up, then save.", false);
                }
                Err(e) => s.note(&e, true),
            },
            Action::StudioSave => {
                let name = s.name.trim().to_string();
                let name = if name.is_empty() {
                    format!("Livery {}", lv.list.len() + 1)
                } else {
                    name
                };
                let id = lv.save(Livery {
                    id: s.id,
                    name,
                    px: s.px.clone(),
                });
                if id == 0 {
                    s.note("You can keep up to 24 liveries. Delete one first.", true);
                } else {
                    s.id = id;
                    buy.livery = id;
                    s.note("Saved. It is selected for your next order.", false);
                }
            }
            Action::StudioDelete if s.id != 0 => {
                let id = s.id;
                lv.delete(id);
                if buy.livery == id {
                    buy.livery = 0;
                }
                s.open = false;
                s.version += 1;
            }
            _ => {}
        }
    }
}

/// Typing into the name and path boxes.
pub fn typing(mut events: EventReader<KeyboardInput>, mut s: ResMut<Studio>) {
    if !s.open {
        events.clear();
        return;
    }
    for ev in events.read() {
        if !ev.state.is_pressed() {
            continue;
        }
        let focus = s.focus;
        match &ev.logical_key {
            Key::Escape => {
                if focus == Focus::None {
                    s.open = false;
                } else {
                    s.focus = Focus::None;
                }
                s.version += 1;
            }
            Key::Enter if focus == Focus::Path => match import(&s.path) {
                Ok(px) => {
                    s.push_undo();
                    s.px = px;
                    s.dirty = true;
                    s.note("Picture imported. Touch it up, then save.", false);
                }
                Err(e) => s.note(&e, true),
            },
            Key::Enter => {
                s.focus = Focus::None;
                s.version += 1;
            }
            Key::Backspace => {
                match focus {
                    Focus::Name => {
                        s.name.pop();
                    }
                    Focus::Path => {
                        s.path.pop();
                    }
                    Focus::None => {}
                }
                s.version += 1;
            }
            Key::Space | Key::Character(_) if focus != Focus::None => {
                let add = match &ev.logical_key {
                    Key::Character(c) => c.to_string(),
                    _ => " ".to_string(),
                };
                for ch in add.chars().filter(|c| !c.is_control()) {
                    match focus {
                        Focus::Name if s.name.chars().count() < NAME_MAX => s.name.push(ch),
                        Focus::Path if s.path.chars().count() < 300 => s.path.push(ch),
                        _ => {}
                    }
                }
                s.version += 1;
            }
            _ => {}
        }
    }
}

/// Mouse drawing on the canvas.
pub fn draw(
    mouse: Res<ButtonInput<MouseButton>>,
    mut s: ResMut<Studio>,
    canvas: Query<&RelativeCursorPosition, With<StudioCanvas>>,
    mut images: ResMut<Assets<Image>>,
) {
    if !s.open {
        return;
    }
    let cell = canvas.single().ok().and_then(|rel| {
        let n = rel.normalized?;
        rel.mouse_over().then_some((
            (((n.x + 0.5) * W as f32).floor() as i32).clamp(0, W as i32 - 1),
            (((n.y + 0.5) * H as f32).floor() as i32).clamp(0, H as i32 - 1),
        ))
    });
    let (tool, col, size) = (s.tool, s.color(), s.brush());
    let ink: Rgba = if tool == 7 { [0, 0, 0, 0] } else { col };

    if mouse.just_pressed(MouseButton::Left) {
        if let Some((x, y)) = cell {
            s.push_undo();
            let base = s.px.clone();
            match tool {
                6 => {
                    liveries::fill(&mut s.px, x, y, ink);
                    s.dirty = true;
                }
                0 | 7 => {
                    liveries::dot(&mut s.px, x, y, size, ink);
                    s.dirty = true;
                    s.stroke = Some((base, (x, y), (x, y)));
                }
                _ => s.stroke = Some((base, (x, y), (x, y))),
            }
            if s.focus != Focus::None {
                s.focus = Focus::None;
                s.version += 1;
            }
        }
    } else if mouse.pressed(MouseButton::Left) {
        if let (Some((x, y)), Some((base, start, last))) = (cell, s.stroke.take()) {
            let mut px = std::mem::take(&mut s.px);
            match tool {
                0 | 7 => liveries::line(&mut px, last.0, last.1, x, y, size, ink),
                _ => {
                    px.copy_from_slice(&base);
                    let (a, b) = (start, (x, y));
                    match tool {
                        1 => liveries::line(&mut px, a.0, a.1, b.0, b.1, size, ink),
                        2 => liveries::rect(&mut px, a.0, a.1, b.0, b.1, false, ink),
                        3 => liveries::rect(&mut px, a.0, a.1, b.0, b.1, true, ink),
                        4 => liveries::ellipse(&mut px, a.0, a.1, b.0, b.1, false, ink),
                        5 => liveries::ellipse(&mut px, a.0, a.1, b.0, b.1, true, ink),
                        _ => {}
                    }
                }
            }
            s.px = px;
            s.stroke = Some((base, start, (x, y)));
            s.dirty = true;
        }
    } else if mouse.just_released(MouseButton::Left) {
        s.stroke = None;
    }

    if s.dirty {
        s.dirty = false;
        if let Some(h) = s.canvas.clone() {
            if let Some(img) = images.get_mut(&h) {
                img.data = Some(s.px.clone());
            }
        }
    }
}

fn swatch(c: Rgba, on: bool) -> (BackgroundColor, BorderColor) {
    (
        BackgroundColor(Color::srgb_u8(c[0], c[1], c[2])),
        BorderColor(if on {
            style::ACCENT
        } else {
            style::PANEL_BORDER
        }),
    )
}

fn field(
    label: &str,
    value: &str,
    focused: bool,
    action: Action,
    f: &UiFonts,
    width: f32,
) -> impl Bundle {
    let shown = if focused {
        format!("{value}|")
    } else if value.is_empty() {
        label.to_string()
    } else {
        value.to_string()
    };
    let color = if value.is_empty() && !focused {
        style::MUTED
    } else {
        style::TEXT
    };
    (
        Button,
        action,
        Node {
            width: Val::Px(width),
            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
            border: UiRect::all(Val::Px(1.0)),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(style::INPUT),
        BorderColor(if focused {
            style::ACCENT
        } else {
            style::PANEL_BORDER
        }),
        BorderRadius::all(Val::Px(8.0)),
        children![text(f, false, 13.0, color, shown)],
    )
}

/// Builds or removes the studio window when its state changes.
pub fn ui(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    s: Res<Studio>,
    lv: Res<Liveries>,
    company: Res<Company>,
    root: Query<Entity, With<StudioRoot>>,
    mut last: Local<u32>,
) {
    if *last == s.version && !(s.open && root.is_empty()) {
        return;
    }
    *last = s.version;
    for e in &root {
        commands.entity(e).despawn();
    }
    if !s.open {
        return;
    }
    let f = &*fonts;
    let canvas = s.canvas.clone();
    commands
        .spawn((
            StudioRoot,
            GameUi,
            Interaction::default(),
            FocusPolicy::Block,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            GlobalZIndex(70),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(W as f32 * ZOOM + 36.0),
                    max_height: Val::Vh(94.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(8.0),
                    padding: UiRect::all(Val::Px(18.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(style::PANEL_SOLID),
                style::panel_shadow(),
                BorderColor(style::ACCENT),
                BorderRadius::all(Val::Px(14.0)),
            ))
            .with_children(|p| {
                p.spawn(Node {
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|r| {
                    r.spawn(text(
                        f,
                        true,
                        20.0,
                        style::TEXT,
                        if s.signature {
                            "Company signature"
                        } else {
                            "Paint studio"
                        },
                    ));
                    r.spawn(button(f, "Close", Action::StudioClose, BtnKind::Small));
                });
                p.spawn(text(
                    f,
                    false,
                    12.0,
                    style::MUTED,
                    if s.signature {
                        "Sign with the mouse. It is shown on your contracts."
                    } else {
                        "The picture is printed on both sides of the bus. Draw it, or import a PNG/JPG."
                    },
                ));
                // name + import
                p.spawn(Node {
                    display: if s.signature {
                        Display::None
                    } else {
                        Display::Flex
                    },
                    column_gap: Val::Px(8.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|r| {
                    r.spawn(field(
                        "Livery name",
                        &s.name,
                        s.focus == Focus::Name,
                        Action::StudioNameFocus,
                        f,
                        200.0,
                    ));
                    r.spawn(field(
                        "Path of a PNG or JPG picture",
                        &s.path,
                        s.focus == Focus::Path,
                        Action::StudioPathFocus,
                        f,
                        360.0,
                    ));
                    r.spawn(button(f, "Import", Action::StudioImport, BtnKind::Small));
                });
                if !s.message.is_empty() {
                    p.spawn(text(
                        f,
                        false,
                        12.0,
                        if s.error { style::DANGER } else { style::ACCENT },
                        s.message.clone(),
                    ));
                }
                // canvas
                p.spawn((
                    Node {
                        width: Val::Px(W as f32 * ZOOM + 4.0),
                        height: Val::Px(H as f32 * ZOOM + 4.0),
                        padding: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(if s.signature {
                        Color::srgb_u8(0xf4, 0xf1, 0xe8)
                    } else {
                        Color::srgb_u8(0x7a, 0x86, 0x96)
                    }),
                ))
                .with_children(|c| {
                    if let Some(h) = canvas {
                        c.spawn((
                            StudioCanvas,
                            ImageNode::new(h),
                            Interaction::default(),
                            RelativeCursorPosition::default(),
                            Node {
                                width: Val::Px(W as f32 * ZOOM),
                                height: Val::Px(H as f32 * ZOOM),
                                ..default()
                            },
                        ));
                    }
                });
                // tools
                p.spawn(Node {
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(4.0),
                    row_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|r| {
                    for (i, n) in TOOLS.iter().enumerate() {
                        let k = if s.tool == i as u8 {
                            BtnKind::Primary
                        } else {
                            BtnKind::Small
                        };
                        r.spawn(button(f, *n, Action::StudioTool(i as u8), k));
                    }
                });
                // brush size + undo/clear
                p.spawn(Node {
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(4.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|r| {
                    r.spawn(text(f, true, 12.0, style::MUTED, "Brush"));
                    for (i, n) in ["1", "2", "4", "8"].iter().enumerate() {
                        let k = if s.size == i as u8 {
                            BtnKind::Primary
                        } else {
                            BtnKind::Small
                        };
                        r.spawn(button(f, *n, Action::StudioSize(i as u8), k));
                    }
                    r.spawn(button(f, "Undo", Action::StudioUndo, BtnKind::Small));
                    r.spawn(button(f, "Clear", Action::StudioClear, BtnKind::Small));
                });
                // palette
                p.spawn(Node {
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(4.0),
                    row_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|r| {
                    for (i, c) in PALETTE.iter().enumerate() {
                        r.spawn((
                            Button,
                            Action::StudioColor(i as u8),
                            Node {
                                width: Val::Px(26.0),
                                height: Val::Px(26.0),
                                border: UiRect::all(Val::Px(if s.color == i as u8 { 3.0 } else { 1.0 })),
                                ..default()
                            },
                            swatch(*c, s.color == i as u8),
                            BorderRadius::all(Val::Px(6.0)),
                        ));
                    }
                });
                // save / delete
                p.spawn(Node {
                    column_gap: Val::Px(8.0),
                    justify_content: JustifyContent::FlexEnd,
                    ..default()
                })
                .with_children(|r| {
                    if (s.signature && !company.signature.is_empty()) || (!s.signature && lv.get(s.id).is_some()) {
                        r.spawn(button(f, "Delete", Action::StudioDelete, BtnKind::Small));
                    }
                    r.spawn(button(
                        f,
                        if s.signature {
                            "Use this signature"
                        } else {
                            "Save livery"
                        },
                        Action::StudioSave,
                        BtnKind::Primary,
                    ));
                });
            });
        });
}
