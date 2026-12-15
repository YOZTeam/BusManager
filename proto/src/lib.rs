//! The language of Bus Manager co-op and multiplayer: what a client may ask for (`Command`), what
//! the server answers (`ServerMsg`) and how both travel (`encode` / `Decoder`, length-prefixed
//! binary frames).
//!
//! Rules every message follows:
//! * Commands are **requests**, never results. The server decides and tells everybody what happened.
//! * Commands are **idempotent where possible** (`SetPaused(true)`, not "toggle"), so a repeated or
//!   late message does no harm.
//! * Nothing here carries a file path, a script or a secret. Every field has a size limit that
//!   [`Command::validate`] and [`ClientMsg::validate`] check before the server looks at it.

use serde::{Deserialize, Serialize};

/// Bumped whenever a message changes shape. Client and server must match exactly.
pub mod client;

pub const PROTOCOL_VERSION: u16 = 1;
/// Default TCP port of a Bus Manager server.
pub const DEFAULT_PORT: u16 = 26500;
/// Largest frame (bytes after the length prefix) either side accepts.
pub const MAX_FRAME: usize = 64 * 1024;
/// A world snapshot travels in pieces of this size, and may not be bigger than this in total.
pub const SNAPSHOT_CHUNK: usize = 32 * 1024;
pub const MAX_SNAPSHOT: usize = 16 * 1024 * 1024;
pub const MAX_NAME: usize = 24;
pub const MAX_CHAT: usize = 200;
pub const MAX_PLAYERS: usize = 8;
/// Highest game speed (x1 .. x3).
pub const MAX_SPEED: u8 = 3;
/// Most buses bought in one order.
pub const MAX_BUY: u8 = 10;
/// Number of part kinds in a parts order and the most units of one kind per order.
pub const PART_KINDS: usize = 7;
pub const MAX_PART_UNITS: u32 = 1000;
/// Highest depot number (0 = main depot, 1.. = external depots).
pub const MAX_DEPOT: u8 = 100;
/// Most waypoints (stops and via points) of one line and the longest line name.
pub const MAX_WAYPOINTS: usize = 400;
pub const MAX_LINE_NAME: usize = 40;
/// Number of shifts a day has (early, day, late).
pub const SHIFTS: u8 = 3;
/// Number of bus groups a line can be limited to (0 = all, 1..=4 one bus category).
pub const GROUPS: u8 = 5;
/// Number of worker roles with their own work hours (mechanic, researcher, cleaner, service).
pub const ROLES: u8 = 4;
/// Largest work-hours step in one command, in half hours (a whole day).
pub const MAX_HOURS_STEPS: i8 = 48;
/// The depot lot is a grid: cell coordinates stay inside this range.
pub const MAX_CELL: i32 = 1000;
/// Researched map tiles lie in a square of this half width around the home tile.
pub const MAX_TILE: i16 = 99;
/// The company signature is a canvas of this size (RGBA pixels), sent as runs of equal pixels.
pub const SIGNATURE_W: usize = 384;
pub const SIGNATURE_H: usize = 64;
/// Most runs one signature may have (keeps the message well under `MAX_FRAME`).
pub const MAX_SIGNATURE_RUNS: usize = 6000;
/// Longest name of a stop or an external depot.
pub const MAX_PLACE_NAME: usize = 40;
/// Item codes of the depot lot (stand, rooms): codes above this do not exist.
pub const MAX_ITEM_CODE: u8 = 63;

/// Number of a player in one session (0 = the Owner, who joined first).
pub type PlayerId = u8;

/// A bus paint job as it travels (the game has the same fields in `fleet::Paint`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaintSpec {
    pub rgb: (u8, u8, u8),
    pub pattern: u8,
    pub accent: u8,
    pub trim: u8,
    pub livery: u8,
}

/// One point of a planned line: a bus stop or a point on the road the line must pass.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Waypoint {
    Stop { index: u32, x: f32, y: f32 },
    Via { x: f32, y: f32 },
}

/// Which time of a line's timetable changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeField {
    First,
    Last,
    Interval,
}

/// Something a player asks the game to do. The first group of commands (time) is already used by the
/// game; the rest of the actions move over one by one (see docs/MULTIPLAYER.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Command {
    /// Pause or resume the shared clock.
    SetPaused(bool),
    /// Resume and set the game speed (1..=MAX_SPEED).
    SetSpeed(u8),

    // --- Fleet ---
    /// Buy `qty` new buses of catalog entry `spec` for depot `home`, with the chosen equipment
    /// bits and paint (`None` = factory paint).
    BuyBus {
        spec: u32,
        qty: u8,
        home: u8,
        equipment: u16,
        paint: Option<PaintSpec>,
    },
    /// Buy offer `id` of today's second-hand market.
    BuyUsed {
        id: u32,
        home: u8,
    },
    SellBus(u32),
    /// Refuel, repair and wash a parked bus as far as the depot has rooms for it.
    ServiceBus(u32),
    RepaintBus {
        bus: u32,
        paint: Option<PaintSpec>,
    },
    UpgradeBus {
        bus: u32,
        kind: u8,
    },
    EquipBus {
        bus: u32,
        kind: u8,
    },
    /// Renew one worn part (`part` is an index into the game's part list).
    RenewPart {
        bus: u32,
        part: u8,
    },
    /// Order spare parts, `units[k]` of part kind k, for the storage.
    OrderParts {
        units: Vec<u32>,
    },

    // --- Lines and timetables ---
    /// Open a new line through these waypoints (at least 2 stops).
    CreateLine {
        name: Option<String>,
        interval: Option<u32>,
        waypoints: Vec<Waypoint>,
    },
    /// Give the line one more / one fewer bus.
    AddLineBus(u16),
    RemoveLineBus(u16),
    /// Move first departure, last departure or interval of a line by `delta` minutes.
    ShiftTimetable {
        line: u16,
        field: TimeField,
        delta: i32,
    },
    /// Move the scheduled arrival at stop visit `visit` of a line by `delta` minutes.
    ShiftStopDue {
        line: u16,
        visit: u8,
        delta: i8,
    },
    /// Make a stop visit a terminus (or not).
    ToggleTerminus {
        line: u16,
        visit: u8,
    },
    /// Fill all scheduled times from the route length.
    EstimateDue {
        line: u16,
    },
    /// Remove all scheduled times and termini of a line.
    ClearStopRules {
        line: u16,
    },
    /// Switch one shift (0..3) on or off for a depot (0 = main) or a bus.
    ToggleDepotShift {
        depot: u8,
        shift: u8,
    },
    ToggleBusShift {
        bus: u32,
        shift: u8,
    },
    /// Next fixed driver of a bus (cycles through free drivers and back to "automatic").
    CycleBusDriver(u32),
    /// Limit a line to one bus group (see `GROUPS`).
    SetLineGroup {
        line: u16,
        group: u8,
    },
    /// Raise (`dir` = 1) or lower (-1) the ticket price of one line / of all lines.
    StepFare {
        line: u16,
        dir: i8,
    },
    StepFareAll {
        dir: i8,
    },

    // --- Staff ---
    HireDriver(u32),
    FireDriver(u32),
    /// Hire a worker (mechanic, researcher, cleaner, service) for depot `depot` (0 = main).
    HireWorker {
        id: u32,
        depot: u8,
    },
    FireWorker(u32),
    MoveWorker {
        id: u32,
        depot: u8,
    },
    /// Move the start or end of a role's work hours by `steps` half hours.
    ShiftWorkHours {
        role: u8,
        end: bool,
        steps: i8,
    },
    /// Hire (+1) or dismiss (-1) one of the company's own ticket inspectors.
    ChangeInspectors(i8),

    // --- Depot and map ---
    /// Build a stand or a room (`item` = the game's item code) with its top-left corner at the cell.
    PlaceItem {
        item: u8,
        col: i32,
        row: i32,
    },
    /// Demolish whatever stands on this cell of the depot lot (half of the price comes back).
    Demolish {
        col: i32,
        row: i32,
    },
    ExpandLot,
    /// Build an external depot on the road node at (x, y).
    BuildExtDepot {
        x: f32,
        y: f32,
    },
    /// Buy one more block of stands for an external depot.
    AddExtStands(u8),
    /// Name an external depot; an empty name goes back to the automatic one.
    RenameExtDepot {
        depot: u8,
        name: String,
    },
    /// Build one of the company's own stations on the road node at (x, y).
    BuildStation {
        x: f32,
        y: f32,
    },
    UpgradeStop(u32),
    /// Upgrade every stop on a line, level by level, as far as the money goes.
    UpgradeAllStops,
    RenameStop {
        stop: u32,
        name: String,
    },
    DemolishStop(u32),

    // --- Money and research ---
    /// Take loan offer number `i` of the bank.
    TakeLoan(u8),
    /// Repay loan number `i` of the list in full.
    RepayLoan(u8),
    SignContract(u32),
    /// Send the researchers' team to negotiate an offer.
    NegotiateContract(u32),
    DeclineContract(u32),
    /// Cancel the signed contract at this position in the list.
    CancelContract(u8),
    /// Start research number `i` of the research table.
    StartResearch(u8),
    /// Research the map tile (x, y) next to the opened area.
    StartTile {
        x: i16,
        y: i16,
    },
    /// Try the failed tile download again.
    RetryTiles,
    /// Stop the running tile download.
    CancelTiles,

    // --- Company ---
    /// Post on the company's social feed (once a day, costs money).
    SocialPost,
    /// Sign contracts with the drawn signature (`true`) or with the name in handwriting.
    SignatureMode {
        drawn: bool,
    },
    /// A new drawn signature: runs of (RGBA pixel as a number, how many in a row), see `rle_encode`.
    SetSignature {
        runs: Vec<(u32, u16)>,
    },
    ClearSignature,
}

/// Packs RGBA pixels (`SIGNATURE_W` x `SIGNATURE_H`) into runs of equal pixels. `None` when the
/// size is wrong or the picture is too detailed for a message.
pub fn rle_encode(px: &[u8]) -> Option<Vec<(u32, u16)>> {
    if px.len() != SIGNATURE_W * SIGNATURE_H * 4 {
        return None;
    }
    let mut runs: Vec<(u32, u16)> = Vec::new();
    for c in px.chunks_exact(4) {
        let v = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        match runs.last_mut() {
            Some((last, n)) if *last == v && *n < u16::MAX => *n += 1,
            _ => {
                if runs.len() == MAX_SIGNATURE_RUNS {
                    return None;
                }
                runs.push((v, 1));
            }
        }
    }
    Some(runs)
}

/// The pixels of `rle_encode`; `None` unless the runs fill the canvas exactly.
pub fn rle_decode(runs: &[(u32, u16)]) -> Option<Vec<u8>> {
    if runs.len() > MAX_SIGNATURE_RUNS {
        return None;
    }
    let total: usize = runs.iter().map(|r| r.1 as usize).sum();
    if total != SIGNATURE_W * SIGNATURE_H || runs.iter().any(|r| r.1 == 0) {
        return None;
    }
    let mut px = Vec::with_capacity(total * 4);
    for (v, n) in runs {
        for _ in 0..*n {
            px.extend_from_slice(&v.to_le_bytes());
        }
    }
    Some(px)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invalid {
    Speed(u8),
    Quantity(u8),
    Depot(u8),
    Parts,
    Waypoints,
    LineName,
    Shift(u8),
    Group(u8),
    Direction(i8),
    Role(u8),
    Steps(i8),
    Cell(i32),
    Position,
    Signature,
    Snapshot,
    Tile(i16),
    Item(u8),
    PlaceName,
    EmptyName,
    NameTooLong,
    ChatTooLong,
    ChatEmpty,
    ControlCharacters,
}

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Invalid::Speed(s) => write!(f, "speed {s} is not allowed"),
            Invalid::Quantity(q) => write!(f, "{q} buses in one order is not allowed"),
            Invalid::Depot(d) => write!(f, "depot {d} does not exist"),
            Invalid::Parts => write!(f, "invalid parts order"),
            Invalid::Waypoints => write!(f, "invalid list of waypoints"),
            Invalid::LineName => write!(f, "invalid line name"),
            Invalid::Shift(s) => write!(f, "shift {s} does not exist"),
            Invalid::Group(g) => write!(f, "bus group {g} does not exist"),
            Invalid::Direction(d) => write!(f, "direction {d} is not allowed"),
            Invalid::Role(r) => write!(f, "role {r} does not exist"),
            Invalid::Cell(c) => write!(f, "cell {c} is outside the lot"),
            Invalid::Position => write!(f, "invalid position"),
            Invalid::Signature => write!(f, "invalid signature"),
            Invalid::Snapshot => write!(f, "invalid or too large world snapshot"),
            Invalid::Tile(t) => write!(f, "tile {t} is outside the map"),
            Invalid::Item(i) => write!(f, "item {i} does not exist"),
            Invalid::PlaceName => write!(f, "invalid name"),
            Invalid::Steps(s) => write!(f, "{s} steps is too many"),
            Invalid::EmptyName => write!(f, "name is empty"),
            Invalid::NameTooLong => write!(f, "name is too long"),
            Invalid::ChatTooLong => write!(f, "message is too long"),
            Invalid::ChatEmpty => write!(f, "message is empty"),
            Invalid::ControlCharacters => write!(f, "text contains control characters"),
        }
    }
}

impl Command {
    /// Checks the values of the command itself (not whether the player may do it right now).
    pub fn validate(&self) -> Result<(), Invalid> {
        match self {
            Command::SetPaused(_) => Ok(()),
            Command::SetSpeed(s) if (1..=MAX_SPEED).contains(s) => Ok(()),
            Command::SetSpeed(s) => Err(Invalid::Speed(*s)),
            Command::BuyBus { qty, home, .. } => {
                if !(1..=MAX_BUY).contains(qty) {
                    Err(Invalid::Quantity(*qty))
                } else if *home > MAX_DEPOT {
                    Err(Invalid::Depot(*home))
                } else {
                    Ok(())
                }
            }
            Command::BuyUsed { home, .. } if *home > MAX_DEPOT => Err(Invalid::Depot(*home)),
            Command::OrderParts { units } => {
                if units.len() != PART_KINDS || units.iter().any(|u| *u > MAX_PART_UNITS) {
                    Err(Invalid::Parts)
                } else {
                    Ok(())
                }
            }
            Command::CreateLine {
                name, waypoints, ..
            } => {
                let stops = waypoints
                    .iter()
                    .filter(|w| matches!(w, Waypoint::Stop { .. }))
                    .count();
                let finite = waypoints.iter().all(|w| match *w {
                    Waypoint::Stop { x, y, .. } | Waypoint::Via { x, y } => {
                        x.is_finite() && y.is_finite()
                    }
                });
                if waypoints.len() > MAX_WAYPOINTS || stops < 2 || !finite {
                    Err(Invalid::Waypoints)
                } else if let Some(n) = name {
                    if n.trim().is_empty()
                        || n.chars().count() > MAX_LINE_NAME
                        || n.chars().any(char::is_control)
                    {
                        Err(Invalid::LineName)
                    } else {
                        Ok(())
                    }
                } else {
                    Ok(())
                }
            }
            Command::ToggleDepotShift { depot, shift } => {
                if *depot > MAX_DEPOT {
                    Err(Invalid::Depot(*depot))
                } else if *shift >= SHIFTS {
                    Err(Invalid::Shift(*shift))
                } else {
                    Ok(())
                }
            }
            Command::ToggleBusShift { shift, .. } if *shift >= SHIFTS => {
                Err(Invalid::Shift(*shift))
            }
            Command::SetLineGroup { group, .. } if *group >= GROUPS => Err(Invalid::Group(*group)),
            Command::StepFare { dir, .. } | Command::StepFareAll { dir }
                if !(-1..=1).contains(dir) =>
            {
                Err(Invalid::Direction(*dir))
            }
            Command::HireWorker { depot, .. } | Command::MoveWorker { depot, .. }
                if *depot > MAX_DEPOT =>
            {
                Err(Invalid::Depot(*depot))
            }
            Command::ShiftWorkHours { role, .. } if *role >= ROLES => Err(Invalid::Role(*role)),
            Command::ShiftWorkHours { steps, .. }
                if steps.unsigned_abs() > MAX_HOURS_STEPS as u8 =>
            {
                Err(Invalid::Steps(*steps))
            }
            Command::ChangeInspectors(d) if *d != 1 && *d != -1 => Err(Invalid::Direction(*d)),
            Command::PlaceItem { item, col, row } => {
                if *item > MAX_ITEM_CODE {
                    Err(Invalid::Item(*item))
                } else {
                    check_cell(*col).and(check_cell(*row))
                }
            }
            Command::Demolish { col, row } => check_cell(*col).and(check_cell(*row)),
            Command::BuildExtDepot { x, y } | Command::BuildStation { x, y }
                if !(x.is_finite() && y.is_finite()) =>
            {
                Err(Invalid::Position)
            }
            Command::AddExtStands(d) if *d >= MAX_DEPOT => Err(Invalid::Depot(*d)),
            Command::RenameExtDepot { depot, name } => {
                if *depot >= MAX_DEPOT {
                    Err(Invalid::Depot(*depot))
                } else {
                    check_place_name(name, true)
                }
            }
            Command::RenameStop { name, .. } => check_place_name(name, false),
            Command::SetSignature { runs } => {
                rle_decode(runs).map(|_| ()).ok_or(Invalid::Signature)
            }
            Command::StartTile { x, y } => {
                let bad = |t: &i16| t.unsigned_abs() > MAX_TILE as u16;
                match [x, y].into_iter().find(|t| bad(t)) {
                    Some(t) => Err(Invalid::Tile(*t)),
                    None => Ok(()),
                }
            }
            Command::ExpandLot
            | Command::BuildExtDepot { .. }
            | Command::BuildStation { .. }
            | Command::AddExtStands(_)
            | Command::UpgradeStop(_)
            | Command::UpgradeAllStops
            | Command::DemolishStop(_)
            | Command::TakeLoan(_)
            | Command::RepayLoan(_)
            | Command::SignContract(_)
            | Command::NegotiateContract(_)
            | Command::DeclineContract(_)
            | Command::CancelContract(_)
            | Command::StartResearch(_)
            | Command::RetryTiles
            | Command::CancelTiles
            | Command::SocialPost
            | Command::SignatureMode { .. }
            | Command::ClearSignature
            | Command::HireDriver(_)
            | Command::FireDriver(_)
            | Command::HireWorker { .. }
            | Command::FireWorker(_)
            | Command::MoveWorker { .. }
            | Command::ShiftWorkHours { .. }
            | Command::ChangeInspectors(_)
            | Command::BuyUsed { .. }
            | Command::AddLineBus(_)
            | Command::RemoveLineBus(_)
            | Command::ShiftTimetable { .. }
            | Command::ShiftStopDue { .. }
            | Command::ToggleTerminus { .. }
            | Command::EstimateDue { .. }
            | Command::ClearStopRules { .. }
            | Command::ToggleBusShift { .. }
            | Command::CycleBusDriver(_)
            | Command::SetLineGroup { .. }
            | Command::StepFare { .. }
            | Command::StepFareAll { .. }
            | Command::SellBus(_)
            | Command::ServiceBus(_)
            | Command::RepaintBus { .. }
            | Command::UpgradeBus { .. }
            | Command::EquipBus { .. }
            | Command::RenewPart { .. } => Ok(()),
        }
    }

    /// Short text for logs (`-debug`).
    pub fn describe(&self) -> String {
        match self {
            Command::SetPaused(true) => "pause".into(),
            Command::SetPaused(false) => "resume".into(),
            Command::SetSpeed(s) => format!("speed x{s}"),
            Command::BuyBus {
                spec, qty, home, ..
            } => format!("buy {qty} x bus type {spec} for depot {home}"),
            Command::BuyUsed { id, home } => format!("buy used bus offer {id} for depot {home}"),
            Command::SellBus(b) => format!("sell bus {b}"),
            Command::ServiceBus(b) => format!("service bus {b}"),
            Command::RepaintBus { bus, .. } => format!("repaint bus {bus}"),
            Command::UpgradeBus { bus, kind } => format!("upgrade {kind} on bus {bus}"),
            Command::EquipBus { bus, kind } => format!("equipment {kind} on bus {bus}"),
            Command::RenewPart { bus, part } => format!("renew part {part} on bus {bus}"),
            Command::OrderParts { units } => format!("order parts {units:?}"),
            Command::CreateLine { waypoints, .. } => {
                format!("create a line with {} waypoints", waypoints.len())
            }
            Command::AddLineBus(l) => format!("add a bus to line {l}"),
            Command::RemoveLineBus(l) => format!("remove a bus from line {l}"),
            Command::ShiftTimetable { line, field, delta } => {
                format!("line {line}: {field:?} {delta:+} min")
            }
            Command::ShiftStopDue { line, visit, delta } => {
                format!("line {line} visit {visit}: due {delta:+} min")
            }
            Command::ToggleTerminus { line, visit } => {
                format!("line {line} visit {visit}: toggle terminus")
            }
            Command::EstimateDue { line } => format!("line {line}: estimate times"),
            Command::ClearStopRules { line } => format!("line {line}: clear stop rules"),
            Command::ToggleDepotShift { depot, shift } => {
                format!("depot {depot}: toggle shift {shift}")
            }
            Command::ToggleBusShift { bus, shift } => format!("bus {bus}: toggle shift {shift}"),
            Command::CycleBusDriver(b) => format!("bus {b}: next fixed driver"),
            Command::SetLineGroup { line, group } => format!("line {line}: group {group}"),
            Command::StepFare { line, dir } => format!("line {line}: fare {dir:+}"),
            Command::StepFareAll { dir } => format!("all lines: fare {dir:+}"),
            Command::HireDriver(i) => format!("hire driver {i}"),
            Command::FireDriver(i) => format!("fire driver {i}"),
            Command::HireWorker { id, depot } => format!("hire worker {id} for depot {depot}"),
            Command::FireWorker(i) => format!("fire worker {i}"),
            Command::MoveWorker { id, depot } => format!("move worker {id} to depot {depot}"),
            Command::ShiftWorkHours { role, end, steps } => format!(
                "role {role}: {} of work hours {steps:+} half hours",
                if *end { "end" } else { "start" }
            ),
            Command::ChangeInspectors(d) => format!("own inspectors {d:+}"),
            Command::PlaceItem { item, col, row } => {
                format!("build item {item} at cell ({col}, {row})")
            }
            Command::Demolish { col, row } => format!("demolish cell ({col}, {row})"),
            Command::ExpandLot => "expand the lot".into(),
            Command::BuildExtDepot { x, y } => {
                format!("build an external depot at ({x:.0}, {y:.0})")
            }
            Command::AddExtStands(d) => format!("more stands for external depot {d}"),
            Command::RenameExtDepot { depot, name } => format!("rename depot {depot} to {name:?}"),
            Command::BuildStation { x, y } => format!("build a station at ({x:.0}, {y:.0})"),
            Command::UpgradeStop(s) => format!("upgrade stop {s}"),
            Command::UpgradeAllStops => "upgrade all stops".into(),
            Command::RenameStop { stop, name } => format!("rename stop {stop} to {name:?}"),
            Command::DemolishStop(s) => format!("demolish station {s}"),
            Command::TakeLoan(i) => format!("take loan offer {i}"),
            Command::RepayLoan(i) => format!("repay loan {i}"),
            Command::SignContract(i) => format!("sign contract offer {i}"),
            Command::NegotiateContract(i) => format!("negotiate contract offer {i}"),
            Command::DeclineContract(i) => format!("decline contract offer {i}"),
            Command::CancelContract(i) => format!("cancel contract {i}"),
            Command::StartResearch(i) => format!("start research {i}"),
            Command::StartTile { x, y } => format!("research map tile ({x}, {y})"),
            Command::RetryTiles => "retry the tile download".into(),
            Command::CancelTiles => "cancel the tile download".into(),
            Command::SocialPost => "post on the social feed".into(),
            Command::SignatureMode { drawn } => {
                format!(
                    "sign with the {}",
                    if *drawn { "drawn signature" } else { "name" }
                )
            }
            Command::SetSignature { runs } => format!("new signature ({} runs)", runs.len()),
            Command::ClearSignature => "remove the signature".into(),
        }
    }
}

/// Client -> server.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ClientMsg {
    Hello {
        protocol: u16,
        name: String,
        /// Empty when the server has no password.
        password: String,
        game_version: String,
    },
    Command(Command),
    Chat(String),
    /// Owner-only server controls.
    Admin(Admin),
    Ping(u32),
    Bye,
}

/// What the Owner (the first player) may do besides playing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Admin {
    Kick(PlayerId),
    /// Forbid (or allow again) selling buses for everybody.
    LockSelling(bool),
}

/// Actions the Owner has locked for the other players.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Locks {
    pub selling: bool,
}

/// Why the server refused a player.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reject {
    /// Different protocol versions: `(server, client)`.
    Protocol(u16, u16),
    WrongPassword,
    Full,
    NameTaken,
    BadName,
    Kicked,
}

/// Server -> client.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ServerMsg {
    Welcome {
        protocol: u16,
        you: PlayerId,
        players: Vec<(PlayerId, String)>,
    },
    Reject(Reject),
    /// A command was accepted and applied; everybody gets this, the sender included.
    Applied {
        by: PlayerId,
        command: Command,
    },
    /// A command was refused (wrong rights, not enough money, ...).
    Denied {
        reason: String,
    },
    Chat {
        from: PlayerId,
        text: String,
    },
    PlayerJoined(PlayerId, String),
    PlayerLeft(PlayerId),
    /// Who the Owner is (sent on join and when it changes).
    Owner(PlayerId),
    Locks(Locks),
    /// The shared clock (sent on join; later changes arrive as `Applied`).
    Clock {
        paused: bool,
        speed: u8,
    },
    /// A line of text from the server itself (console `say`, announcements).
    Notice(String),
    /// A piece of the whole game state (a save file's bytes). Pieces arrive in order, `part`
    /// counting from 0; [`SnapshotAssembler`] puts them together.
    Snapshot {
        part: u32,
        parts: u32,
        bytes: Vec<u8>,
    },
    Pong(u32),
}

impl ClientMsg {
    pub fn validate(&self) -> Result<(), Invalid> {
        match self {
            ClientMsg::Hello { name, .. } => check_name(name),
            ClientMsg::Command(c) => c.validate(),
            ClientMsg::Chat(t) => check_chat(t),
            ClientMsg::Admin(_) | ClientMsg::Ping(_) | ClientMsg::Bye => Ok(()),
        }
    }
}

pub fn check_name(name: &str) -> Result<(), Invalid> {
    let n = name.trim();
    if n.is_empty() {
        return Err(Invalid::EmptyName);
    }
    if n.chars().count() > MAX_NAME {
        return Err(Invalid::NameTooLong);
    }
    if n.chars().any(char::is_control) {
        return Err(Invalid::ControlCharacters);
    }
    Ok(())
}

fn check_cell(c: i32) -> Result<(), Invalid> {
    if c.unsigned_abs() > MAX_CELL as u32 {
        Err(Invalid::Cell(c))
    } else {
        Ok(())
    }
}

/// Names of stops and depots: at most `MAX_PLACE_NAME` characters, no control characters.
/// An empty name is allowed only where it means "automatic".
pub fn check_place_name(name: &str, empty_ok: bool) -> Result<(), Invalid> {
    let n = name.trim();
    if (n.is_empty() && !empty_ok)
        || n.chars().count() > MAX_PLACE_NAME
        || n.chars().any(char::is_control)
    {
        Err(Invalid::PlaceName)
    } else {
        Ok(())
    }
}

pub fn check_chat(text: &str) -> Result<(), Invalid> {
    let t = text.trim();
    if t.is_empty() {
        return Err(Invalid::ChatEmpty);
    }
    if t.chars().count() > MAX_CHAT {
        return Err(Invalid::ChatTooLong);
    }
    if t.chars().any(|c| c.is_control() && c != '\n') {
        return Err(Invalid::ControlCharacters);
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub enum FrameError {
    /// The length prefix is above [`MAX_FRAME`]: the connection must be closed.
    TooLarge(usize),
    /// The bytes are not a valid message of this protocol version.
    Malformed,
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FrameError::TooLarge(n) => write!(f, "frame of {n} bytes is too large"),
            FrameError::Malformed => write!(f, "malformed message"),
        }
    }
}

/// One frame: 4 bytes little-endian length, then the message.
pub fn encode<T: Serialize>(msg: &T) -> Result<Vec<u8>, FrameError> {
    let body = postcard::to_stdvec(msg).map_err(|_| FrameError::Malformed)?;
    if body.len() > MAX_FRAME {
        return Err(FrameError::TooLarge(body.len()));
    }
    let mut out = Vec::with_capacity(4 + body.len());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// Collects the bytes read from a socket and hands out whole messages.
#[derive(Default)]
pub struct Decoder {
    buf: Vec<u8>,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// The next complete message, `Ok(None)` when more bytes are needed.
    pub fn next_msg<T: for<'a> Deserialize<'a>>(&mut self) -> Result<Option<T>, FrameError> {
        if self.buf.len() < 4 {
            return Ok(None);
        }
        let len = u32::from_le_bytes([self.buf[0], self.buf[1], self.buf[2], self.buf[3]]) as usize;
        if len > MAX_FRAME {
            return Err(FrameError::TooLarge(len));
        }
        if self.buf.len() < 4 + len {
            return Ok(None);
        }
        let msg = postcard::from_bytes(&self.buf[4..4 + len]).map_err(|_| FrameError::Malformed);
        self.buf.drain(..4 + len);
        msg.map(Some)
    }
}

/// The pieces of one snapshot for sending.
pub fn split_snapshot(bytes: &[u8]) -> Result<Vec<ServerMsg>, Invalid> {
    if bytes.len() > MAX_SNAPSHOT {
        return Err(Invalid::Snapshot);
    }
    let parts = bytes.len().div_ceil(SNAPSHOT_CHUNK).max(1) as u32;
    Ok((0..parts)
        .map(|i| ServerMsg::Snapshot {
            part: i,
            parts,
            bytes: bytes
                .chunks(SNAPSHOT_CHUNK)
                .nth(i as usize)
                .unwrap_or(&[])
                .to_vec(),
        })
        .collect())
}

/// Collects `ServerMsg::Snapshot` pieces on the receiving side; never trusts what the sender claims.
#[derive(Default)]
pub struct SnapshotAssembler {
    parts: u32,
    next: u32,
    data: Vec<u8>,
}

impl SnapshotAssembler {
    /// `Ok(Some(bytes))` when the last piece arrived; `Err` for pieces that do not fit together
    /// (start over after an error).
    pub fn push(
        &mut self,
        part: u32,
        parts: u32,
        bytes: &[u8],
    ) -> Result<Option<Vec<u8>>, Invalid> {
        if part == 0 {
            *self = SnapshotAssembler::default();
            if parts == 0 || parts as usize > MAX_SNAPSHOT / SNAPSHOT_CHUNK + 1 {
                return Err(Invalid::Snapshot);
            }
            self.parts = parts;
        }
        if self.parts == 0
            || parts != self.parts
            || part != self.next
            || bytes.len() > SNAPSHOT_CHUNK
        {
            *self = SnapshotAssembler::default();
            return Err(Invalid::Snapshot);
        }
        if self.data.len() + bytes.len() > MAX_SNAPSHOT {
            *self = SnapshotAssembler::default();
            return Err(Invalid::Snapshot);
        }
        self.data.extend_from_slice(bytes);
        self.next += 1;
        if self.next == self.parts {
            self.parts = 0;
            self.next = 0;
            return Ok(Some(std::mem::take(&mut self.data)));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hello() -> ClientMsg {
        ClientMsg::Hello {
            protocol: PROTOCOL_VERSION,
            name: "Adam".into(),
            password: String::new(),
            game_version: "0.4.26".into(),
        }
    }

    #[test]
    fn round_trip_in_pieces() {
        let msgs = vec![
            hello(),
            ClientMsg::Command(Command::SetSpeed(2)),
            ClientMsg::Chat("hello".into()),
            ClientMsg::Ping(7),
            ClientMsg::Bye,
        ];
        let mut bytes = Vec::new();
        for m in &msgs {
            bytes.extend(encode(m).unwrap());
        }
        let mut dec = Decoder::default();
        let mut got = Vec::new();
        // Feed one byte at a time: a socket may deliver any split.
        for b in bytes {
            dec.push(&[b]);
            while let Some(m) = dec.next_msg::<ClientMsg>().unwrap() {
                got.push(m);
            }
        }
        assert_eq!(got, msgs);
    }

    #[test]
    fn fleet_commands_round_trip() {
        let cmds = vec![
            Command::BuyBus {
                spec: 3,
                qty: 5,
                home: 1,
                equipment: 0x7f,
                paint: Some(PaintSpec {
                    rgb: (1, 2, 3),
                    pattern: 1,
                    accent: 2,
                    trim: 3,
                    livery: 4,
                }),
            },
            Command::BuyUsed { id: 4200, home: 0 },
            Command::SellBus(9),
            Command::ServiceBus(9),
            Command::RepaintBus {
                bus: 1,
                paint: None,
            },
            Command::UpgradeBus { bus: 1, kind: 2 },
            Command::EquipBus { bus: 1, kind: 6 },
            Command::RenewPart { bus: 1, part: 3 },
            Command::OrderParts {
                units: vec![1; PART_KINDS],
            },
        ];
        let mut dec = Decoder::default();
        for c in &cmds {
            dec.push(&encode(&ClientMsg::Command(c.clone())).unwrap());
        }
        for c in cmds {
            assert_eq!(
                dec.next_msg::<ClientMsg>().unwrap(),
                Some(ClientMsg::Command(c))
            );
        }
    }

    #[test]
    fn line_commands_round_trip_and_validate() {
        let wp = |i| Waypoint::Stop {
            index: i,
            x: 1.5,
            y: -2.5,
        };
        let create = |waypoints, name: Option<&str>| Command::CreateLine {
            name: name.map(str::to_string),
            interval: Some(15),
            waypoints,
        };
        let ok = create(
            vec![wp(1), Waypoint::Via { x: 0.0, y: 1.0 }, wp(2)],
            Some("Line 1"),
        );
        assert!(ok.validate().is_ok());
        assert_eq!(
            create(vec![wp(1)], None).validate(),
            Err(Invalid::Waypoints)
        );
        assert_eq!(
            create(vec![wp(1), Waypoint::Via { x: 0.0, y: 0.0 }], None).validate(),
            Err(Invalid::Waypoints)
        );
        let nan = Waypoint::Stop {
            index: 1,
            x: f32::NAN,
            y: 0.0,
        };
        assert_eq!(
            create(vec![wp(1), nan], None).validate(),
            Err(Invalid::Waypoints)
        );
        assert_eq!(
            create(vec![wp(1); MAX_WAYPOINTS + 1], None).validate(),
            Err(Invalid::Waypoints)
        );
        assert_eq!(
            create(vec![wp(1), wp(2)], Some("  ")).validate(),
            Err(Invalid::LineName)
        );
        assert_eq!(
            create(vec![wp(1), wp(2)], Some(&"x".repeat(41))).validate(),
            Err(Invalid::LineName)
        );
        assert_eq!(
            Command::ToggleDepotShift { depot: 0, shift: 3 }.validate(),
            Err(Invalid::Shift(3))
        );
        assert_eq!(
            Command::ToggleBusShift { bus: 1, shift: 9 }.validate(),
            Err(Invalid::Shift(9))
        );
        assert_eq!(
            Command::SetLineGroup { line: 0, group: 5 }.validate(),
            Err(Invalid::Group(5))
        );
        assert_eq!(
            Command::StepFare { line: 0, dir: 2 }.validate(),
            Err(Invalid::Direction(2))
        );
        assert!(Command::StepFareAll { dir: -1 }.validate().is_ok());
        let cmds = vec![
            ok,
            Command::ShiftTimetable {
                line: 3,
                field: TimeField::Interval,
                delta: -5,
            },
            Command::ShiftStopDue {
                line: 1,
                visit: 4,
                delta: 1,
            },
            Command::CycleBusDriver(7),
        ];
        let mut dec = Decoder::default();
        for c in &cmds {
            dec.push(&encode(&ClientMsg::Command(c.clone())).unwrap());
        }
        for c in cmds {
            assert_eq!(
                dec.next_msg::<ClientMsg>().unwrap(),
                Some(ClientMsg::Command(c))
            );
        }
    }

    #[test]
    fn staff_commands_validate_and_round_trip() {
        assert!(Command::HireDriver(3).validate().is_ok());
        assert!(Command::HireWorker { id: 9, depot: 100 }.validate().is_ok());
        assert_eq!(
            Command::HireWorker { id: 9, depot: 101 }.validate(),
            Err(Invalid::Depot(101))
        );
        assert_eq!(
            Command::MoveWorker { id: 9, depot: 200 }.validate(),
            Err(Invalid::Depot(200))
        );
        let hours = |role, steps| Command::ShiftWorkHours {
            role,
            end: false,
            steps,
        };
        assert!(hours(3, -48).validate().is_ok());
        assert_eq!(hours(4, 1).validate(), Err(Invalid::Role(4)));
        assert_eq!(hours(0, 49).validate(), Err(Invalid::Steps(49)));
        assert_eq!(hours(0, i8::MIN).validate(), Err(Invalid::Steps(i8::MIN)));
        assert!(Command::ChangeInspectors(1).validate().is_ok());
        assert_eq!(
            Command::ChangeInspectors(0).validate(),
            Err(Invalid::Direction(0))
        );
        assert_eq!(
            Command::ChangeInspectors(5).validate(),
            Err(Invalid::Direction(5))
        );
        let cmd = Command::MoveWorker {
            id: 70001,
            depot: 2,
        };
        let mut dec = Decoder::default();
        dec.push(&encode(&ClientMsg::Command(cmd.clone())).unwrap());
        assert_eq!(
            dec.next_msg::<ClientMsg>().unwrap(),
            Some(ClientMsg::Command(cmd))
        );
    }

    #[test]
    fn depot_and_map_commands_validate_and_round_trip() {
        let place = |item, col, row| Command::PlaceItem { item, col, row };
        assert!(place(0, 5, -3).validate().is_ok());
        assert!(place(MAX_ITEM_CODE, MAX_CELL, -MAX_CELL).validate().is_ok());
        assert_eq!(place(64, 0, 0).validate(), Err(Invalid::Item(64)));
        assert_eq!(
            place(0, MAX_CELL + 1, 0).validate(),
            Err(Invalid::Cell(MAX_CELL + 1))
        );
        // i32::MIN has no absolute value: it must be refused, not overflow.
        assert_eq!(
            Command::Demolish {
                col: 0,
                row: i32::MIN
            }
            .validate(),
            Err(Invalid::Cell(i32::MIN))
        );
        assert_eq!(
            Command::BuildStation {
                x: f32::INFINITY,
                y: 0.0
            }
            .validate(),
            Err(Invalid::Position)
        );
        assert!(Command::BuildExtDepot { x: 1.0, y: 2.0 }.validate().is_ok());
        let rename = |name: &str| Command::RenameStop {
            stop: 3,
            name: name.to_string(),
        };
        assert!(rename("Central").validate().is_ok());
        assert_eq!(rename("  ").validate(), Err(Invalid::PlaceName));
        assert_eq!(rename(&"x".repeat(41)).validate(), Err(Invalid::PlaceName));
        assert_eq!(rename("a\nb").validate(), Err(Invalid::PlaceName));
        // A depot may go back to its automatic (empty) name.
        let depot = |name: &str| Command::RenameExtDepot {
            depot: 1,
            name: name.to_string(),
        };
        assert!(depot("").validate().is_ok());
        assert_eq!(depot("a\u{7}").validate(), Err(Invalid::PlaceName));
        assert_eq!(
            Command::AddExtStands(100).validate(),
            Err(Invalid::Depot(100))
        );
        let cmds = vec![
            place(2, -1, 7),
            Command::ExpandLot,
            Command::BuildStation { x: 12.5, y: -3.0 },
            rename("Central"),
            Command::UpgradeAllStops,
        ];
        let mut dec = Decoder::default();
        for c in &cmds {
            dec.push(&encode(&ClientMsg::Command(c.clone())).unwrap());
        }
        for c in cmds {
            assert_eq!(
                dec.next_msg::<ClientMsg>().unwrap(),
                Some(ClientMsg::Command(c))
            );
        }
    }

    #[test]
    fn server_messages_round_trip() {
        let m = ServerMsg::Welcome {
            protocol: PROTOCOL_VERSION,
            you: 0,
            players: vec![(0, "Adam".into()), (1, "Sara".into())],
        };
        let mut dec = Decoder::default();
        dec.push(&encode(&m).unwrap());
        assert_eq!(dec.next_msg::<ServerMsg>().unwrap(), Some(m));
        assert_eq!(dec.next_msg::<ServerMsg>().unwrap(), None);
    }

    #[test]
    fn oversized_length_is_refused() {
        let mut dec = Decoder::default();
        dec.push(&((MAX_FRAME as u32 + 1).to_le_bytes()));
        assert_eq!(
            dec.next_msg::<ClientMsg>(),
            Err(FrameError::TooLarge(MAX_FRAME + 1))
        );
    }

    #[test]
    fn garbage_is_malformed_not_a_panic() {
        let mut dec = Decoder::default();
        dec.push(&[3, 0, 0, 0, 0xff, 0xff, 0xff]);
        assert_eq!(dec.next_msg::<ClientMsg>(), Err(FrameError::Malformed));
        // Truncated data of a valid-looking prefix just waits for more bytes.
        let mut dec = Decoder::default();
        dec.push(&[9, 0, 0, 0, 1]);
        assert_eq!(dec.next_msg::<ClientMsg>(), Ok(None));
    }

    #[test]
    fn random_bytes_never_panic() {
        // Cheap fuzz: a simple generator, many shapes of input.
        let mut x: u32 = 12345;
        for _ in 0..2000 {
            let mut dec = Decoder::default();
            let n = (x % 40) as usize;
            let mut bytes = Vec::new();
            for _ in 0..n {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                bytes.push((x >> 24) as u8);
            }
            dec.push(&bytes);
            let _ = dec.next_msg::<ClientMsg>();
            let _ = dec.next_msg::<ServerMsg>();
        }
    }

    #[test]
    fn validation() {
        assert!(Command::SetSpeed(1).validate().is_ok());
        assert!(Command::SetSpeed(3).validate().is_ok());
        assert_eq!(Command::SetSpeed(0).validate(), Err(Invalid::Speed(0)));
        assert_eq!(Command::SetSpeed(4).validate(), Err(Invalid::Speed(4)));
        assert!(Command::SetPaused(true).validate().is_ok());
        assert_eq!(check_name("  "), Err(Invalid::EmptyName));
        assert_eq!(check_name(&"x".repeat(25)), Err(Invalid::NameTooLong));
        assert_eq!(check_name("a\u{7}b"), Err(Invalid::ControlCharacters));
        assert!(check_name("Adam").is_ok());
        let buy = |qty, home| Command::BuyBus {
            spec: 0,
            qty,
            home,
            equipment: 0,
            paint: None,
        };
        assert!(buy(1, 0).validate().is_ok());
        assert!(buy(10, 100).validate().is_ok());
        assert_eq!(buy(0, 0).validate(), Err(Invalid::Quantity(0)));
        assert_eq!(buy(11, 0).validate(), Err(Invalid::Quantity(11)));
        assert_eq!(buy(1, 101).validate(), Err(Invalid::Depot(101)));
        assert!(Command::OrderParts {
            units: vec![0; PART_KINDS]
        }
        .validate()
        .is_ok());
        assert_eq!(
            Command::OrderParts { units: vec![0; 3] }.validate(),
            Err(Invalid::Parts)
        );
        assert_eq!(
            Command::OrderParts {
                units: vec![MAX_PART_UNITS + 1; PART_KINDS]
            }
            .validate(),
            Err(Invalid::Parts)
        );
        assert_eq!(check_chat(""), Err(Invalid::ChatEmpty));
        assert_eq!(check_chat(&"x".repeat(201)), Err(Invalid::ChatTooLong));
        assert!(check_chat("two\nlines").is_ok());
        assert!(hello().validate().is_ok());
    }

    #[test]
    fn money_and_research_commands_validate_and_round_trip() {
        assert!(Command::StartTile { x: 99, y: -99 }.validate().is_ok());
        assert_eq!(
            Command::StartTile { x: 100, y: 0 }.validate(),
            Err(Invalid::Tile(100))
        );
        assert_eq!(
            Command::StartTile { x: 0, y: i16::MIN }.validate(),
            Err(Invalid::Tile(i16::MIN))
        );
        for c in [
            Command::TakeLoan(2),
            Command::RepayLoan(0),
            Command::SignContract(7),
            Command::NegotiateContract(7),
            Command::DeclineContract(7),
            Command::CancelContract(1),
            Command::StartResearch(3),
            Command::StartTile { x: -4, y: 5 },
            Command::RetryTiles,
            Command::CancelTiles,
        ] {
            assert!(c.validate().is_ok());
            assert!(!c.describe().is_empty());
            let bytes = encode(&ClientMsg::Command(c.clone())).unwrap();
            let mut d = Decoder::default();
            d.push(&bytes);
            assert_eq!(
                d.next_msg::<ClientMsg>().unwrap(),
                Some(ClientMsg::Command(c))
            );
        }
    }

    #[test]
    fn company_commands_and_signature_packing() {
        let n = SIGNATURE_W * SIGNATURE_H;
        // An empty canvas is one run; a drawn stroke adds a few.
        let mut px = vec![0u8; n * 4];
        assert_eq!(rle_encode(&px).unwrap().len(), 1);
        for i in 1000..1100 {
            px[i * 4..i * 4 + 4].copy_from_slice(&[10, 20, 30, 255]);
        }
        let runs = rle_encode(&px).unwrap();
        assert_eq!(runs.len(), 3);
        assert_eq!(rle_decode(&runs).unwrap(), px);
        assert!(Command::SetSignature { runs: runs.clone() }
            .validate()
            .is_ok());
        // A message with a full signature stays small.
        let bytes = encode(&ClientMsg::Command(Command::SetSignature { runs })).unwrap();
        assert!(bytes.len() < 100);
        // Too short, too long, empty runs and too many runs are refused.
        let bad = |runs: Vec<(u32, u16)>| Command::SetSignature { runs }.validate();
        assert_eq!(bad(vec![(0, 5)]), Err(Invalid::Signature));
        assert_eq!(
            bad(vec![(0, u16::MAX), (0, u16::MAX)]),
            Err(Invalid::Signature)
        );
        assert_eq!(bad(vec![(1, 0), (0, n as u16)]), Err(Invalid::Signature));
        assert_eq!(
            bad(vec![(7, 1); MAX_SIGNATURE_RUNS + 1]),
            Err(Invalid::Signature)
        );
        // A picture of pure noise cannot be sent.
        let noise: Vec<u8> = (0..n * 4).map(|i| (i * 7 + i / 4) as u8).collect();
        assert!(rle_encode(&noise).is_none());
        assert!(rle_encode(&[0; 8]).is_none());
        for c in [
            Command::SocialPost,
            Command::SignatureMode { drawn: true },
            Command::ClearSignature,
        ] {
            assert!(c.validate().is_ok());
            assert!(!c.describe().is_empty());
        }
    }

    #[test]
    fn snapshots_split_and_join() {
        for len in [
            0usize,
            1,
            SNAPSHOT_CHUNK - 1,
            SNAPSHOT_CHUNK,
            SNAPSHOT_CHUNK + 1,
            5 * SNAPSHOT_CHUNK + 17,
        ] {
            let data: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
            let msgs = split_snapshot(&data).unwrap();
            let mut a = SnapshotAssembler::default();
            let mut out = None;
            for m in &msgs {
                // Every piece fits in a frame.
                assert!(encode(m).unwrap().len() <= MAX_FRAME);
                let ServerMsg::Snapshot { part, parts, bytes } = m else {
                    panic!()
                };
                out = a.push(*part, *parts, bytes).unwrap();
            }
            assert_eq!(out, Some(data));
        }
        assert!(split_snapshot(&vec![0; MAX_SNAPSHOT + 1]).is_err());
    }

    #[test]
    fn snapshot_assembler_rejects_nonsense() {
        let mut a = SnapshotAssembler::default();
        // Starting in the middle, a gap, a changed count, a huge piece, a huge claim.
        assert!(a.push(1, 3, &[1]).is_err());
        assert!(a.push(0, 3, &[1]).unwrap().is_none());
        assert!(a.push(2, 3, &[1]).is_err());
        assert!(a.push(0, 3, &[1]).unwrap().is_none());
        assert!(a.push(1, 4, &[1]).is_err());
        assert!(a.push(0, 2, &[1]).unwrap().is_none());
        assert!(a.push(1, 2, &vec![0; SNAPSHOT_CHUNK + 1]).is_err());
        assert!(a.push(0, 0, &[]).is_err());
        assert!(a.push(0, u32::MAX, &[]).is_err());
        // It recovers: a fresh, valid snapshot still goes through.
        assert!(a.push(0, 2, &[1]).unwrap().is_none());
        assert_eq!(a.push(1, 2, &[2]).unwrap(), Some(vec![1, 2]));
    }
}
