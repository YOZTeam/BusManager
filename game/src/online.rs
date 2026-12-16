//! Playing together: the "Play online" screen and the link to a server.
//!
//! While connected, commands go to the server (`commands::route_actions` and `commands::divert`)
//! and come back as `GameCommand { remote: true }` for every player, so all games run the same
//! company. The pure parts live in [`Online::on_event`] (a small state machine, unit tested); the
//! systems below only move data between it, the menu and the game.

use std::sync::Mutex;

use bevy::{input::keyboard::KeyboardInput, prelude::*};
use busmanager_proto::{
    client::{Connection, Event, Link, LinkEvent},
    ClientMsg, Command, PlayerId,
};
use busmanager_server::{config::Config, net::Server, room::Room, world::SimBackend};

use crate::{
    commands::{GameCommand, LocalPlayer},
    menu::{Menu, Screen},
    save::SaveData,
    style,
    ui::{Action, UiAction, UiFonts},
    AppState, Economy,
};

#[derive(Default, PartialEq, Eq, Clone, Copy, Debug)]
pub enum Phase {
    /// Not connected: single player.
    #[default]
    Idle,
    /// Connected, waiting for the world.
    Joining,
    /// The world arrived and the game is loading it; what happens meanwhile waits in the backlog.
    Starting,
    /// In the game and talking to the server.
    Playing,
}

/// The server's world, as a save (compared and printed by size only).
pub struct ServerWorld(pub SaveData);

impl std::fmt::Debug for ServerWorld {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ServerWorld(day {})", self.0.day())
    }
}

impl PartialEq for ServerWorld {
    fn eq(&self, other: &Self) -> bool {
        self.0.day() == other.0.day()
    }
}

/// What the game must do after a server message.
#[derive(Debug, PartialEq)]
pub enum Step {
    /// Load this world (the same city) and start playing.
    StartGame(Box<ServerWorld>),
    /// Run a command the server accepted.
    Apply {
        by: PlayerId,
        command: Command,
    },
    Say(String),
    Chat {
        from: String,
        text: String,
    },
    Clock {
        paused: bool,
        speed: u8,
    },
    /// A later full snapshot: compare it with this game and fix drift.
    Sync(Box<ServerWorld>),
    /// Back to single player, with the reason.
    Ended(String),
}

/// The latest snapshot that still has to be compared with the running game.
#[derive(Resource, Default)]
pub struct SyncInbox(Option<SaveData>);

/// Compares the server's snapshot with this game: money follows the server, and a game whose
/// buses, lines or buildings differ is rebuilt from the snapshot (the loading screen shows).
pub fn resync(world: &mut World) {
    let Some(data) = world.resource_mut::<SyncInbox>().0.take() else {
        return;
    };
    let Some(mine) = crate::save::collect(world) else {
        return;
    };
    if world
        .resource_mut::<Online>()
        .judge(mine.structure(), data.structure())
    {
        world.insert_resource(crate::save::PendingLoad(Some(data)));
        let now = world.resource::<Time<Real>>().elapsed_secs();
        world
            .resource_mut::<crate::loading::Loading>()
            .ready(Some("Syncing with the server"), now);
        return;
    }
    if let Some(mut e) = world.get_resource_mut::<Economy>() {
        if (e.money - data.money()).abs() > 0.5 {
            e.money = data.money();
        }
    }
}

#[derive(Resource, Default)]
pub struct Online {
    conn: Mutex<Option<Connection>>,
    server: Mutex<Option<Server>>,
    link: Link,
    pub phase: Phase,
    /// The game is its own server: its world is already the right one, no snapshot needed.
    hosting: bool,
    backlog: Vec<Step>,
    /// Snapshots in a row that did not match this game.
    strikes: u8,
}

impl Online {
    pub fn connect(&mut self, address: &str, name: &str, password: &str) {
        self.reset();
        *self.conn.lock().unwrap() =
            Some(Connection::connect(address, name, password, crate::VERSION));
        self.phase = Phase::Joining;
    }

    /// Our game becomes the server's world: start serving it and join our own server.
    pub fn host(&mut self, cfg: Config, backend: SimBackend, name: &str) -> Result<(), String> {
        self.reset();
        let port = cfg.port;
        let password = cfg.password.clone();
        let room = Room::new(cfg, Box::new(backend));
        let server = Server::start(room).map_err(|e| format!("cannot host: {e}"))?;
        *self.server.lock().unwrap() = Some(server);
        *self.conn.lock().unwrap() = Some(Connection::connect(
            &format!("127.0.0.1:{port}"),
            name,
            &password,
            crate::VERSION,
        ));
        self.hosting = true;
        self.phase = Phase::Starting;
        Ok(())
    }

    /// Leaves the server (and stops our own one, if we host).
    pub fn reset(&mut self) {
        if let Some(c) = self.conn.lock().unwrap().take() {
            c.close();
        }
        if let Some(s) = self.server.lock().unwrap().take() {
            s.request_stop();
        }
        self.link = Link::default();
        self.backlog.clear();
        self.hosting = false;
        self.phase = Phase::Idle;
    }

    pub fn chat(&self, text: &str) {
        if let Some(c) = self.conn.lock().unwrap().as_ref() {
            c.send(ClientMsg::Chat(text.to_string()));
        }
    }

    /// "Adam (Owner), Eve" for the corner of the screen.
    pub fn roster(&self) -> String {
        self.link
            .players
            .iter()
            .map(|(id, name)| {
                if Some(*id) == self.link.owner {
                    format!("{name} (Owner)")
                } else {
                    name.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn me(&self) -> Option<PlayerId> {
        self.link.me
    }

    /// Do commands go to the server right now?
    pub fn sending(&self) -> bool {
        self.phase == Phase::Playing && self.link.me.is_some()
    }

    pub fn send(&self, command: Command) {
        if let Some(c) = self.conn.lock().unwrap().as_ref() {
            c.send(ClientMsg::Command(command));
        }
    }

    fn poll(&mut self) -> Vec<Event> {
        self.conn
            .lock()
            .unwrap()
            .as_ref()
            .map(|c| c.poll())
            .unwrap_or_default()
    }

    /// The game finished loading: replay what arrived meanwhile.
    pub fn begin_play(&mut self) -> Vec<Step> {
        if self.phase != Phase::Starting {
            return Vec::new();
        }
        self.phase = Phase::Playing;
        std::mem::take(&mut self.backlog)
    }

    /// A server snapshot was compared with this game: must the game be rebuilt from it? Two
    /// differing snapshots in a row are needed (a command may still be on its way).
    pub fn judge(&mut self, mine: u64, theirs: u64) -> bool {
        if mine == theirs {
            self.strikes = 0;
            return false;
        }
        self.strikes += 1;
        if self.strikes < 2 {
            return false;
        }
        self.strikes = 0;
        self.backlog.clear();
        self.phase = Phase::Starting;
        true
    }

    /// The loading failed (for example the map differs): leave.
    pub fn abort(&mut self) {
        self.reset();
    }

    /// One message from the server. Returns what the game must do now.
    pub fn on_event(&mut self, event: Event) -> Vec<Step> {
        let mut out = Vec::new();
        for ev in self.link.handle(event) {
            let step = match ev {
                LinkEvent::Joined { .. } => None,
                LinkEvent::Snapshot(bytes) => match serde_json::from_slice::<SaveData>(&bytes) {
                    Err(e) => {
                        self.reset();
                        Some(Step::Ended(format!(
                            "the server's world is unreadable: {e}"
                        )))
                    }
                    Ok(data) => match self.phase {
                        Phase::Joining => {
                            self.phase = Phase::Starting;
                            Some(Step::StartGame(Box::new(ServerWorld(data))))
                        }
                        Phase::Playing => Some(Step::Sync(Box::new(ServerWorld(data)))),
                        _ => None,
                    },
                },
                LinkEvent::Applied { by, command } => Some(Step::Apply { by, command }),
                LinkEvent::Denied(why) => Some(Step::Say(why)),
                LinkEvent::Notice(t) => Some(Step::Say(t)),
                LinkEvent::Chat { from, text } => Some(Step::Chat { from, text }),
                LinkEvent::PlayerJoined(n) => Some(Step::Say(format!("{n} joined"))),
                LinkEvent::PlayerLeft(n) => Some(Step::Say(format!("{n} left"))),
                LinkEvent::Rights => None,
                LinkEvent::Clock { paused, speed } => Some(Step::Clock { paused, speed }),
                LinkEvent::Ended(why) => {
                    self.reset();
                    Some(Step::Ended(why))
                }
            };
            let Some(step) = step else { continue };
            // While the world is loading nothing may be applied yet.
            let waits = self.phase == Phase::Starting
                && matches!(
                    step,
                    Step::Apply { .. } | Step::Clock { .. } | Step::Sync(_)
                );
            if waits {
                self.backlog.push(step);
            } else {
                out.push(step);
            }
        }
        out
    }
}

// ---------------------------------------------------------------- the screen

#[derive(PartialEq, Clone, Copy, Default)]
enum Field {
    #[default]
    Address,
    Name,
    Password,
}

#[derive(Resource)]
struct JoinForm {
    address: String,
    name: String,
    password: String,
    focus: Field,
    message: String,
    error: bool,
}

impl Default for JoinForm {
    fn default() -> Self {
        JoinForm {
            address: String::new(),
            name: String::new(),
            password: String::new(),
            focus: Field::Address,
            message: String::new(),
            error: false,
        }
    }
}

#[derive(Component)]
struct FieldText(u8);
#[derive(Component)]
struct JoinMessage;

pub struct OnlinePlugin;

impl Plugin for OnlinePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<JoinForm>()
            .add_systems(
                Update,
                (join_input, join_actions, join_render)
                    .chain()
                    .run_if(in_state(AppState::Menu)),
            )
            .add_systems(
                Update,
                (
                    online_poll.before(crate::commands::divert),
                    resync.after(online_poll),
                ),
            )
            .add_systems(OnEnter(AppState::Playing), start_playing)
            .add_systems(OnEnter(AppState::Menu), leave_server)
            .add_systems(OnEnter(AppState::Playing), spawn_chat)
            .add_systems(
                Update,
                (chat_input, chat_render)
                    .chain()
                    .run_if(in_state(AppState::Playing)),
            );
    }
}

fn label(f: &UiFonts, s: &str) -> impl Bundle {
    crate::ui::text(f, true, 12.0, style::MUTED, s.to_string())
}

fn field(f: &UiFonts, i: u8) -> impl Bundle {
    (
        Button,
        Action::JoinField(i),
        Node {
            flex_grow: 1.0,
            padding: UiRect::axes(Val::Px(14.0), Val::Px(11.0)),
            border: UiRect::all(Val::Px(2.0)),
            ..default()
        },
        BackgroundColor(style::INPUT),
        BorderColor(style::PANEL_BORDER),
        BorderRadius::all(Val::Px(10.0)),
        crate::ui::ButtonColors {
            normal: style::INPUT,
            hover: style::INPUT,
            pressed: style::INPUT,
            border: style::PANEL_BORDER,
            toggle: false,
        },
        children![(
            FieldText(i),
            crate::ui::text(f, false, 17.0, style::TEXT, "")
        )],
    )
}

/// Builds the "Play online" screen.
pub fn join_screen(root: &mut ChildSpawnerCommands, f: &UiFonts, can_host: bool) {
    crate::menu::panel_screen(root, f, "Play online", 660.0, Screen::Main, |p| {
        p.spawn(crate::ui::text(
            f,
            false,
            14.0,
            style::MUTED,
            "Run one company together. Join a friend's or a dedicated server, or host your latest save yourself (port 26500 must be reachable).",
        ));
        p.spawn(label(f, "SERVER ADDRESS"));
        p.spawn(field(f, 0));
        p.spawn(label(f, "YOUR PLAYER NAME"));
        p.spawn(field(f, 1));
        p.spawn(label(f, "PASSWORD (IF ANY)"));
        p.spawn(field(f, 2));
        p.spawn((
            JoinMessage,
            crate::ui::text(f, false, 14.0, style::ACCENT, ""),
        ));
        p.spawn(Node {
            column_gap: Val::Px(12.0),
            ..default()
        })
        .with_children(|row| {
            row.spawn(crate::ui::button(
                f,
                "Join",
                Action::JoinConnect,
                crate::ui::BtnKind::Primary,
            ));
            if can_host {
                row.spawn(crate::ui::button(
                    f,
                    "Host my latest save",
                    Action::JoinHost,
                    crate::ui::BtnKind::Small,
                ));
            }
        });
    });
}

fn join_input(
    mut events: EventReader<KeyboardInput>,
    menu: Res<Menu>,
    mut form: ResMut<JoinForm>,
    mut ui_events: EventWriter<UiAction>,
) {
    use bevy::input::keyboard::Key;
    if menu.screen != Screen::Join {
        events.clear();
        return;
    }
    for ev in events.read() {
        if !ev.state.is_pressed() {
            continue;
        }
        match &ev.logical_key {
            Key::Tab => {
                form.focus = match form.focus {
                    Field::Address => Field::Name,
                    Field::Name => Field::Password,
                    Field::Password => Field::Address,
                };
            }
            Key::Enter => {
                ui_events.write(UiAction(Action::JoinConnect));
            }
            Key::Backspace => {
                focused(&mut form).pop();
            }
            Key::Space | Key::Character(_) => {
                let s = match &ev.logical_key {
                    Key::Character(s) => s.to_string(),
                    _ => " ".to_string(),
                };
                let buf = focused(&mut form);
                for ch in s.chars().filter(|c| !c.is_control()) {
                    if buf.chars().count() < 64 {
                        buf.push(ch);
                    }
                }
            }
            _ => {}
        }
    }
}

fn focused(form: &mut JoinForm) -> &mut String {
    match form.focus {
        Field::Address => &mut form.address,
        Field::Name => &mut form.name,
        Field::Password => &mut form.password,
    }
}

/// A usable player name: the company name or the typed one, trimmed.
fn player_name(form: &JoinForm, fallback: &str) -> String {
    let n = form.name.trim();
    let n = if n.is_empty() { fallback.trim() } else { n };
    n.chars().take(24).collect()
}

#[allow(clippy::too_many_arguments)]
fn join_actions(
    mut events: EventReader<UiAction>,
    mut form: ResMut<JoinForm>,
    mut online: ResMut<Online>,
    mut menu: ResMut<Menu>,
    company: Res<crate::company::Company>,
    inbox: Res<crate::menu::Inbox>,
    mut images: ResMut<Assets<Image>>,
    mut comp: ResMut<crate::company::Company>,
) {
    let _ = &company;
    for UiAction(a) in events.read() {
        match *a {
            Action::JoinField(i) => {
                form.focus = match i {
                    0 => Field::Address,
                    1 => Field::Name,
                    _ => Field::Password,
                };
            }
            Action::JoinConnect => {
                if form.address.trim().is_empty() {
                    form.message = "Type the server address first, like play.example.com".into();
                    form.error = true;
                    continue;
                }
                let name = player_name(&form, &comp.name);
                if name.is_empty() {
                    form.message = "Type the name other players will see.".into();
                    form.error = true;
                    form.focus = Field::Name;
                    continue;
                }
                online.connect(form.address.trim(), &name, &form.password);
                form.message = format!("Connecting to {}", form.address.trim());
                form.error = false;
                menu.set_joining(true);
            }
            Action::JoinHost => {
                let name = player_name(&form, &comp.name);
                if name.is_empty() {
                    form.message = "Type the name other players will see.".into();
                    form.error = true;
                    form.focus = Field::Name;
                    continue;
                }
                let cfg = Config {
                    password: form.password.clone(),
                    name: format!("{name}'s company"),
                    ..Config::default()
                };
                if !menu.host_latest_save(&inbox, &mut comp, &mut images, cfg, name) {
                    form.message =
                        "There is no saved game to host yet. Play a bit and save first.".into();
                    form.error = true;
                } else {
                    form.message.clear();
                }
            }
            _ => {}
        }
    }
}

fn join_render(
    time: Res<Time<Real>>,
    form: Res<JoinForm>,
    online: Res<Online>,
    mut fields: Query<(&FieldText, &mut Text, &mut TextColor), Without<JoinMessage>>,
    mut msg: Query<(&mut Text, &mut TextColor), With<JoinMessage>>,
) {
    let on = (time.elapsed_secs() * 2.0) as i64 % 2 == 0;
    for (f, mut t, mut c) in &mut fields {
        let (value, hint, focus, secret) = match f.0 {
            0 => (
                &form.address,
                "e.g. play.example.com",
                Field::Address,
                false,
            ),
            1 => (&form.name, "e.g. Adam", Field::Name, false),
            _ => (&form.password, "leave empty if none", Field::Password, true),
        };
        let focused = form.focus == focus;
        let caret = if focused && on { "|" } else { " " };
        if value.is_empty() {
            t.0 = format!(
                "{}{}",
                if focused { caret } else { "" },
                crate::i18n::tr(hint)
            );
            c.0 = style::MUTED;
        } else {
            let shown = if secret {
                "•".repeat(value.chars().count())
            } else {
                value.clone()
            };
            t.0 = format!("{shown}{}", if focused { caret } else { "" });
            c.0 = style::TEXT;
        }
    }
    if let Ok((mut t, mut c)) = msg.single_mut() {
        t.0 = form.message.clone();
        c.0 = if form.error {
            style::DANGER
        } else {
            style::ACCENT
        };
        let _ = &online;
    }
}

// ---------------------------------------------------------------- in the game

#[allow(clippy::too_many_arguments)]
fn online_poll(
    mut online: ResMut<Online>,
    mut form: ResMut<JoinForm>,
    mut menu: ResMut<Menu>,
    inbox: Res<crate::menu::Inbox>,
    mut company: ResMut<crate::company::Company>,
    mut images: ResMut<Assets<Image>>,
    mut me: ResMut<LocalPlayer>,
    mut eco: ResMut<Economy>,
    real: Res<Time<Real>>,
    mut vtime: ResMut<Time<Virtual>>,
    mut out: EventWriter<GameCommand>,
    state: Res<State<AppState>>,
    mut chat: ResMut<Chat>,
    mut sync: ResMut<SyncInbox>,
) {
    if online.phase == Phase::Idle {
        // The menu may have found the world unusable.
        if let Some(why) = menu.take_online_error() {
            form.message = why;
            form.error = true;
        }
        return;
    }
    if let Some(why) = menu.take_online_error() {
        online.abort();
        me.0 = 0;
        form.message = why;
        form.error = true;
        return;
    }
    let mut steps = Vec::new();
    for ev in online.poll() {
        steps.extend(online.on_event(ev));
    }
    if online.me() != Some(me.0) {
        if let Some(id) = online.me() {
            me.0 = id;
        }
    }
    for step in steps {
        match step {
            Step::Sync(data) => sync.0 = Some(data.0),
            Step::StartGame(data) => {
                menu.begin_online_load(&inbox, data.0, &mut company, &mut images);
            }
            other => apply_step(
                other,
                &mut online,
                &mut eco,
                &real,
                &mut vtime,
                &mut out,
                &mut me,
                &mut form,
                &mut chat,
                &state,
            ),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_step(
    step: Step,
    online: &mut Online,
    eco: &mut Economy,
    real: &Time<Real>,
    vtime: &mut Time<Virtual>,
    out: &mut EventWriter<GameCommand>,
    me: &mut LocalPlayer,
    form: &mut JoinForm,
    chat: &mut Chat,
    state: &State<AppState>,
) {
    let _ = online;
    match step {
        Step::Apply { by, command } => {
            out.write(GameCommand {
                remote: true,
                player: by,
                command,
            });
        }
        Step::Say(t) => {
            if *state.get() == AppState::Playing {
                eco.say(real, t);
            } else {
                form.message = t;
                form.error = false;
            }
        }
        Step::Chat { from, text } => {
            eco.say(real, format!("{from}: {text}"));
            chat.push(real.elapsed_secs_f64(), from, text);
        }
        Step::Clock { paused, speed } => {
            for command in [Command::SetPaused(paused), Command::SetSpeed(speed)] {
                out.write(GameCommand {
                    remote: true,
                    player: 0,
                    command,
                });
            }
        }
        Step::Sync(_) => {}
        Step::Ended(why) => {
            me.0 = 0;
            if *state.get() == AppState::Playing {
                eco.say(
                    real,
                    format!("Disconnected: {why}. You are playing alone now."),
                );
                let _ = vtime;
            } else {
                form.message = why;
                form.error = true;
            }
        }
        Step::StartGame(_) => {}
    }
}

/// Back in the main menu: hang up (and stop our own server).
fn leave_server(mut online: ResMut<Online>, mut me: ResMut<LocalPlayer>) {
    online.reset();
    me.0 = 0;
}

/// The game just started: replay what the server said while it was loading.
fn start_playing(mut online: ResMut<Online>, mut out: EventWriter<GameCommand>) {
    for step in online.begin_play() {
        match step {
            Step::Apply { by, command } => {
                out.write(GameCommand {
                    remote: true,
                    player: by,
                    command,
                });
            }
            Step::Clock { paused, speed } => {
                for command in [Command::SetPaused(paused), Command::SetSpeed(speed)] {
                    out.write(GameCommand {
                        remote: true,
                        player: 0,
                        command,
                    });
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- chat window

/// Chat: Enter opens the line, Enter sends, Escape closes. While it is open the hotkeys sleep.
#[derive(Resource, Default)]
pub struct Chat {
    pub open: bool,
    input: String,
    /// (time, who, what), newest last.
    log: Vec<(f64, String, String)>,
}

const CHAT_KEEP: usize = 50;
const CHAT_SHOW: usize = 6;
/// Seconds a line stays visible after it arrived (all of them show while the line is open).
const CHAT_FADE: f64 = 15.0;

impl Chat {
    fn push(&mut self, now: f64, from: String, text: String) {
        self.log.push((now, from, text));
        if self.log.len() > CHAT_KEEP {
            self.log.remove(0);
        }
    }

    /// What the chat box shows.
    fn view(&self, now: f64, roster: &str, caret: bool) -> String {
        let mut lines = vec![format!("Online: {roster}")];
        let recent = self
            .log
            .iter()
            .filter(|(t, _, _)| self.open || now - t < CHAT_FADE)
            .rev()
            .take(CHAT_SHOW)
            .collect::<Vec<_>>();
        for (_, from, text) in recent.into_iter().rev() {
            lines.push(format!("{from}: {text}"));
        }
        if self.open {
            lines.push(format!("> {}{}", self.input, if caret { "|" } else { " " }));
        } else {
            lines.push("Enter = chat".into());
        }
        lines.join("\n")
    }
}

#[derive(Component)]
struct ChatRoot;
#[derive(Component)]
struct ChatText;

fn spawn_chat(mut commands: Commands, fonts: Res<UiFonts>, existing: Query<(), With<ChatRoot>>) {
    if !existing.is_empty() {
        return;
    }
    commands
        .spawn((
            ChatRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(12.0),
                bottom: Val::Px(150.0),
                max_width: Val::Px(420.0),
                padding: UiRect::all(Val::Px(8.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
            BorderRadius::all(Val::Px(8.0)),
            GlobalZIndex(55),
        ))
        .with_child((
            ChatText,
            crate::ui::text(&fonts, false, 14.0, style::TEXT, ""),
        ));
}

fn chat_input(mut events: EventReader<KeyboardInput>, online: Res<Online>, mut chat: ResMut<Chat>) {
    use bevy::input::keyboard::Key;
    if !online.sending() {
        chat.open = false;
        chat.input.clear();
        events.clear();
        return;
    }
    for ev in events.read() {
        if !ev.state.is_pressed() {
            continue;
        }
        match &ev.logical_key {
            Key::Enter => {
                if chat.open {
                    let text = chat.input.trim().to_string();
                    if !text.is_empty() {
                        online.chat(&text);
                    }
                    chat.input.clear();
                    chat.open = false;
                } else {
                    chat.open = true;
                }
            }
            Key::Escape => {
                chat.open = false;
                chat.input.clear();
            }
            Key::Backspace if chat.open => {
                chat.input.pop();
            }
            Key::Space | Key::Character(_) if chat.open => {
                let s = match &ev.logical_key {
                    Key::Character(s) => s.to_string(),
                    _ => " ".to_string(),
                };
                for ch in s.chars().filter(|c| !c.is_control()) {
                    if chat.input.chars().count() < 200 {
                        chat.input.push(ch);
                    }
                }
            }
            _ => {}
        }
    }
}

fn chat_render(
    time: Res<Time<Real>>,
    online: Res<Online>,
    chat: Res<Chat>,
    mut root: Query<&mut Node, With<ChatRoot>>,
    mut text: Query<&mut Text, With<ChatText>>,
) {
    let show = online.sending();
    if let Ok(mut n) = root.single_mut() {
        let want = if show { Display::Flex } else { Display::None };
        if n.display != want {
            n.display = want;
        }
    }
    if !show {
        return;
    }
    let now = time.elapsed_secs_f64();
    let caret = (time.elapsed_secs() * 2.0) as i64 % 2 == 0;
    if let Ok(mut t) = text.single_mut() {
        let v = chat.view(now, &online.roster(), caret);
        if t.0 != v {
            t.0 = v;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use busmanager_proto::{split_snapshot, ServerMsg, PROTOCOL_VERSION};

    fn welcome(you: PlayerId) -> Event {
        Event::Message(ServerMsg::Welcome {
            protocol: PROTOCOL_VERSION,
            you,
            players: vec![(you, "Eve".into())],
        })
    }

    fn world() -> Vec<u8> {
        // A save is plain JSON; the smallest valid one comes from a default Host.
        let host = busmanager_sim::host::Host::new(
            busmanager_sim::linecmd::test_map(),
            crate::save::GameMode::Sandbox,
            busmanager_sim::session::Place {
                osm_type: "relation".into(),
                osm_id: 1,
                display_name: "Testville".into(),
            },
            "Co-op Buses",
        );
        serde_json::to_vec(&host.save_data().expect("save")).unwrap()
    }

    fn snapshot_events(bytes: &[u8]) -> Vec<Event> {
        split_snapshot(bytes)
            .unwrap()
            .into_iter()
            .map(Event::Message)
            .collect()
    }

    #[test]
    fn joining_loads_the_world_then_replays_what_came_meanwhile() {
        let mut o = Online {
            phase: Phase::Joining,
            ..Online::default()
        };
        assert!(o.on_event(welcome(2)).is_empty());
        let mut steps = Vec::new();
        for e in snapshot_events(&world()) {
            steps.extend(o.on_event(e));
        }
        assert!(matches!(steps.as_slice(), [Step::StartGame(_)]));
        assert_eq!(o.phase, Phase::Starting);
        assert!(!o.sending());

        // While the game loads, a command arrives: it waits.
        let waiting = o.on_event(Event::Message(ServerMsg::Applied {
            by: 1,
            command: Command::SetPaused(true),
        }));
        assert!(waiting.is_empty());
        // Chat still shows at once.
        let chat = o.on_event(Event::Message(ServerMsg::Notice("hi".into())));
        assert_eq!(chat, vec![Step::Say("hi".into())]);

        let replay = o.begin_play();
        assert_eq!(
            replay,
            vec![Step::Apply {
                by: 1,
                command: Command::SetPaused(true)
            }]
        );
        assert_eq!(o.phase, Phase::Playing);
        assert!(o.sending());
    }

    #[test]
    fn a_later_snapshot_only_syncs_money() {
        let mut o = Online {
            phase: Phase::Playing,
            ..Online::default()
        };
        o.on_event(welcome(1));
        let mut steps = Vec::new();
        for e in snapshot_events(&world()) {
            steps.extend(o.on_event(e));
        }
        assert!(matches!(steps.as_slice(), [Step::Sync(_)]));
    }

    #[test]
    fn a_broken_world_ends_the_join() {
        let mut o = Online {
            phase: Phase::Joining,
            ..Online::default()
        };
        let mut steps = Vec::new();
        for e in snapshot_events(b"not a save") {
            steps.extend(o.on_event(e));
        }
        assert!(matches!(steps.as_slice(), [Step::Ended(_)]));
        assert_eq!(o.phase, Phase::Idle);
    }

    #[test]
    fn the_server_going_away_returns_to_single_player() {
        let mut o = Online {
            phase: Phase::Playing,
            ..Online::default()
        };
        o.on_event(welcome(2));
        let steps = o.on_event(Event::Closed("lost the connection".into()));
        assert_eq!(steps, vec![Step::Ended("lost the connection".into())]);
        assert_eq!(o.phase, Phase::Idle);
        assert!(!o.sending());
    }

    #[test]
    fn chat_shows_recent_lines_and_the_open_line() {
        let mut c = Chat::default();
        for i in 0..10 {
            c.push(100.0, "Eve".into(), format!("m{i}"));
        }
        assert_eq!(c.log.len(), 10);
        let closed = c.view(101.0, "Adam (Owner), Eve", false);
        assert!(closed.starts_with("Online: Adam (Owner), Eve"));
        assert!(closed.contains("Eve: m9") && !closed.contains("Eve: m3"));
        assert!(closed.ends_with("Enter = chat"));
        // Old lines fade while the line is closed, and come back when it is open.
        assert!(!c.view(200.0, "x", false).contains("m9"));
        c.open = true;
        c.input = "hi".into();
        let open = c.view(200.0, "x", true);
        assert!(open.contains("m9") && open.ends_with("> hi|"));
        for i in 0..100 {
            c.push(0.0, "A".into(), i.to_string());
        }
        assert_eq!(c.log.len(), CHAT_KEEP);
    }

    #[test]
    fn two_mismatching_snapshots_in_a_row_rebuild_the_game() {
        let mut o = Online {
            phase: Phase::Playing,
            ..Online::default()
        };
        assert!(!o.judge(1, 1));
        assert!(!o.judge(1, 2), "one mismatch may be a command on its way");
        assert!(!o.judge(1, 1), "a match clears the count");
        assert!(!o.judge(1, 2));
        assert!(o.judge(1, 3));
        assert_eq!(o.phase, Phase::Starting, "commands wait while rebuilding");
        assert!(o.begin_play().is_empty());
        assert_eq!(o.phase, Phase::Playing);
    }

    #[test]
    fn the_roster_marks_the_owner() {
        let mut o = Online::default();
        o.on_event(welcome(1));
        o.on_event(Event::Message(ServerMsg::Owner(1)));
        o.on_event(Event::Message(ServerMsg::PlayerJoined(2, "Bob".into())));
        assert_eq!(o.roster(), "Eve (Owner), Bob");
    }

    #[test]
    fn nothing_is_sent_before_the_game_runs() {
        let mut o = Online::default();
        assert!(!o.sending());
        o.phase = Phase::Playing;
        assert!(!o.sending(), "no player number yet");
        o.on_event(welcome(3));
        assert!(o.sending());
    }
}
