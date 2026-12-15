//! The command layer: what players *ask* for goes through here, so a server can decide it later.
//!
//! ```text
//!   click / key -> UiAction -> route_actions -> Command -> GameCommand (who, what) -> apply_commands
//! ```
//!
//! In single player the command is applied at once for player 0. In a co-op game `route_actions`
//! will send the command to the server instead, and `apply_commands` will run what the server
//! announces (`ServerMsg::Applied`) for every player, the sender included. The game rules therefore
//! only ever run in `apply_*` functions, never in the click handlers.
//!
//! Migrated so far: pause and speed, and the fleet group (see `fleetcmd`). The rest of the actions move over group by group.

use crate::buildcmd::BuildWorld;
use crate::bus_menu::{BuyState, Market};
use crate::companycmd::CompanyWorld;
use crate::crew::Crew;
use crate::depot::Selected;
use crate::extdepot::ExtDepots;
use crate::finance::Finance;
use crate::fleet::{Catalog, Fleet};
use crate::fleetcmd::FleetWorld;
use crate::inspect::Inspectors;
use crate::linecmd::LineWorld;
use crate::lineedit::LineEdit;
use crate::moneycmd::MoneyWorld;
use crate::ops::{DepotSite, GameClock, Staff};
use crate::osm::MapData;
use crate::planner::{Draft, DraftMeta};
use crate::render::{Icons, StopMarker};
use crate::research::Research;
use crate::roster::Roster;
use crate::save::Session;
use crate::staffcmd::StaffWorld;
use crate::staffui::{StaffView, TimetableUi};
use crate::stations::Stations;
use crate::stock::Stock;
use crate::stopcard::StopCard;
use crate::stopup::StopUpgrades;
use crate::ui::{Action, UiAction};
use crate::{Bus, DestWeights, Economy, Lines, StopQueues, Tool};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use busmanager_proto::{Command, PaintSpec, PlayerId, TimeField, Waypoint};

/// A command that is ready to run, with the player who asked for it.
#[derive(Event, Clone, Debug)]
pub struct GameCommand {
    /// True when the server already accepted it (so it must not be sent again).
    pub remote: bool,
    pub player: PlayerId,
    pub command: Command,
}

/// Which player this game is. Always 0 until a server assigns numbers.
#[derive(Resource, Default)]
pub struct LocalPlayer(pub PlayerId);

pub use busmanager_sim::reply::After;

/// Everything `command_for` needs to know about the player's screen and the game.
pub struct RouteCtx<'a> {
    pub paused: bool,
    pub buy: &'a BuyState,
    pub market: &'a Market,
    pub catalog: &'a Catalog,
    pub fleet: &'a Fleet,
    pub draft: [u32; crate::stock::KINDS],
    pub ext_depots: usize,
    /// The line planner: the route being drawn (empty when not drawing) with its name and interval.
    pub drawing: bool,
    pub waypoints: Vec<Waypoint>,
    pub line_name: Option<String>,
    pub line_interval: Option<u32>,
    /// The line open in the line editor / the timetable window.
    pub edit_line: Option<usize>,
    pub tt_line: Option<usize>,
    /// Staff screen: the depot chosen for new hires, and every worker's depot (id, depot).
    pub staff_site: u8,
    pub worker_depots: Vec<(u32, usize)>,
}

impl RouteCtx<'_> {
    /// The depot the buy menu points at (an unknown one means the main depot).
    fn home(&self) -> u8 {
        let h = self.buy.home;
        if h <= self.ext_depots {
            h.min(busmanager_proto::MAX_DEPOT as usize) as u8
        } else {
            0
        }
    }
}

/// The command a click or key stands for, if it changes the shared game.
/// The pause button is a toggle for the player, but the command says what the clock should
/// become, so a repeated message does no harm. Settings of the buy menu (colours, amount,
/// equipment, depot) travel inside the command: the server never looks at the player's screen.
pub fn command_for(action: &Action, ctx: &RouteCtx) -> Option<Command> {
    Some(match *action {
        Action::Pause => Command::SetPaused(!ctx.paused),
        Action::Speed(n) => Command::SetSpeed(n),
        Action::Buy(i) => {
            let spec = ctx.catalog.0.get(i)?;
            Command::BuyBus {
                spec: i as u32,
                qty: ctx.buy.qty,
                home: ctx.home(),
                equipment: ctx.buy.equipment,
                paint: ctx.buy.paint_for(spec).map(PaintSpec::from),
            }
        }
        Action::BuyUsed(k) => Command::BuyUsed {
            id: ctx.market.items.get(k)?.id,
            home: ctx.home(),
        },
        Action::Sell(id) => Command::SellBus(id),
        Action::Service(id) => Command::ServiceBus(id),
        Action::Repaint(id) => {
            let bus = ctx.fleet.get(id)?;
            let spec = ctx.catalog.0.get(bus.spec)?;
            Command::RepaintBus {
                bus: id,
                paint: ctx.buy.paint_for(spec).map(PaintSpec::from),
            }
        }
        Action::BusUpgrade(bus, kind) => Command::UpgradeBus { bus, kind },
        Action::BusEquip(bus, kind) => Command::EquipBus { bus, kind },
        Action::BusPart(bus, part) => Command::RenewPart { bus, part },
        Action::PartOrder => Command::OrderParts {
            units: ctx.draft.to_vec(),
        },
        Action::Finish if ctx.drawing => Command::CreateLine {
            name: ctx.line_name.clone(),
            interval: ctx.line_interval,
            waypoints: ctx.waypoints.clone(),
        },
        Action::AddBus(i) => Command::AddLineBus(i as u16),
        Action::RemoveBus(i) => Command::RemoveLineBus(i as u16),
        Action::TtFirst(d) => Command::ShiftTimetable {
            line: ctx.tt_line? as u16,
            field: TimeField::First,
            delta: d,
        },
        Action::TtLast(d) => Command::ShiftTimetable {
            line: ctx.tt_line? as u16,
            field: TimeField::Last,
            delta: d,
        },
        Action::TtInterval(d) => Command::ShiftTimetable {
            line: ctx.tt_line? as u16,
            field: TimeField::Interval,
            delta: d,
        },
        Action::LeDue(visit, delta) => Command::ShiftStopDue {
            line: ctx.edit_line? as u16,
            visit,
            delta,
        },
        Action::LeTerminus(visit) => Command::ToggleTerminus {
            line: ctx.edit_line? as u16,
            visit,
        },
        Action::LeEstimate => Command::EstimateDue {
            line: ctx.edit_line? as u16,
        },
        Action::LeClear => Command::ClearStopRules {
            line: ctx.edit_line? as u16,
        },
        Action::DepotShift(depot, shift) => Command::ToggleDepotShift { depot, shift },
        Action::BusShift(bus, shift) => Command::ToggleBusShift { bus, shift },
        Action::BusDriver(bus) => Command::CycleBusDriver(bus),
        Action::LineGroup(line, group) => Command::SetLineGroup { line, group },
        Action::Fare(line, dir) => Command::StepFare {
            line: line as u16,
            dir,
        },
        Action::FareAll(dir) => Command::StepFareAll { dir },
        Action::TakeLoan(i) => Command::TakeLoan(i),
        Action::RepayLoan(i) => Command::RepayLoan(i),
        Action::ContractSign(id) => Command::SignContract(id),
        Action::ContractNegotiate(id) => Command::NegotiateContract(id),
        Action::ContractDecline(id) => Command::DeclineContract(id),
        Action::ContractCancel(i) => Command::CancelContract(i),
        Action::StartResearch(i) => Command::StartResearch(i),
        Action::StartTile(x, y) => Command::StartTile { x, y },
        Action::RetryTiles => Command::RetryTiles,
        Action::CancelTiles => Command::CancelTiles,
        Action::SocialPost => Command::SocialPost,
        Action::SignatureMode(m) => Command::SignatureMode { drawn: m == 1 },
        Action::ExpandLot => Command::ExpandLot,
        Action::ExtStands(k) => Command::AddExtStands(k),
        Action::StopUpgrade(i) => Command::UpgradeStop(i as u32),
        Action::StopUpgradeAll => Command::UpgradeAllStops,
        Action::StopDemolish(i) => Command::DemolishStop(i as u32),
        Action::Hire(id) if id < crate::crew::ID_BASE => Command::HireDriver(id),
        Action::Hire(id) => Command::HireWorker {
            id,
            depot: ctx.staff_site.min(ctx.ext_depots as u8),
        },
        Action::Fire(id) if id < crate::crew::ID_BASE => Command::FireDriver(id),
        Action::Fire(id) => Command::FireWorker(id),
        Action::CrewMove(id) => {
            let current = ctx.worker_depots.iter().find(|(w, _)| *w == id)?.1;
            Command::MoveWorker {
                id,
                depot: ((current + 1) % (ctx.ext_depots + 1)) as u8,
            }
        }
        Action::CrewStart(role, steps) => Command::ShiftWorkHours {
            role,
            end: false,
            steps,
        },
        Action::CrewEnd(role, steps) => Command::ShiftWorkHours {
            role,
            end: true,
            steps,
        },
        Action::InspectorHire(d) => Command::ChangeInspectors(d.signum()),
        _ => return None,
    })
}

/// Runs a time command on the shared clock. `false` = not a time command.
pub fn apply_time(command: &Command, vtime: &mut Time<Virtual>) -> bool {
    match command {
        Command::SetPaused(true) => vtime.pause(),
        Command::SetPaused(false) => vtime.unpause(),
        Command::SetSpeed(n) => {
            vtime.unpause();
            vtime.set_relative_speed(*n as f32);
        }
        _ => return false,
    }
    true
}

/// What a player's own screen does after a command went through (see `fleetcmd::After`).
#[derive(Event, Clone, Debug)]
pub struct Outcome {
    pub player: PlayerId,
    pub after: After,
}

/// What the player's screen holds that commands are made from.
#[derive(SystemParam)]
pub struct Screen<'w> {
    buy: Res<'w, BuyState>,
    market: Res<'w, Market>,
    catalog: Res<'w, Catalog>,
    fleet: Res<'w, Fleet>,
    stock: Res<'w, Stock>,
    ext: Res<'w, ExtDepots>,
    tool: Res<'w, Tool>,
    draft: Res<'w, Draft>,
    meta: Res<'w, DraftMeta>,
    map: Res<'w, MapData>,
    edit: Res<'w, LineEdit>,
    tt: Res<'w, TimetableUi>,
    crew: Res<'w, Crew>,
    sv: Res<'w, StaffView>,
}

pub fn route_actions(
    mut actions: EventReader<UiAction>,
    vtime: Res<Time<Virtual>>,
    me: Res<LocalPlayer>,
    screen: Screen,
    mut eco: ResMut<Economy>,
    real: Res<Time<Real>>,
    mut out: EventWriter<GameCommand>,
    online: Res<crate::online::Online>,
) {
    let mut paused = vtime.is_paused();
    let drawing = *screen.tool == Tool::Drawing;
    for UiAction(a) in actions.read() {
        if *a == Action::Finish && drawing && screen.draft.stop_count() < 2 {
            eco.say(&real, "Select at least 2 stops first");
            continue;
        }
        let ctx = RouteCtx {
            paused,
            buy: &screen.buy,
            market: &screen.market,
            catalog: &screen.catalog,
            fleet: &screen.fleet,
            draft: screen.stock.draft,
            ext_depots: screen.ext.list.len(),
            drawing,
            waypoints: if drawing && *a == Action::Finish {
                screen
                    .draft
                    .0
                    .iter()
                    .map(|w| Waypoint::from(&crate::save::saved_wp(&screen.map, w)))
                    .collect()
            } else {
                Vec::new()
            },
            line_name: screen.meta.name.clone(),
            line_interval: screen.meta.interval,
            edit_line: screen.edit.open,
            tt_line: screen.tt.0,
            staff_site: screen.sv.site,
            worker_depots: if matches!(a, Action::CrewMove(_)) {
                screen
                    .crew
                    .workers
                    .iter()
                    .map(|w| (w.id, w.depot))
                    .collect()
            } else {
                Vec::new()
            },
        };
        if let Some(command) = command_for(a, &ctx) {
            if let Command::SetPaused(p) = command {
                paused = p; // two clicks in one frame
            }
            if online.sending() {
                online.send(command);
                continue;
            }
            // Single player: the "server" is this program and always agrees.
            out.write(GameCommand {
                remote: false,
                player: me.0,
                command,
            });
        }
    }
}

/// While playing on a server, commands written by other parts of the game go to the server
/// instead of being applied here; they come back as `remote` ones once the server accepts them.
pub fn divert(mut events: ResMut<Events<GameCommand>>, online: Res<crate::online::Online>) {
    if !online.sending() {
        return;
    }
    let all: Vec<GameCommand> = events.drain().collect();
    for c in all {
        if c.remote {
            events.send(c);
        } else {
            online.send(c.command);
        }
    }
}

pub fn apply_commands(mut cmds: EventReader<GameCommand>, mut vtime: ResMut<Time<Virtual>>) {
    for GameCommand {
        player, command, ..
    } in cmds.read()
    {
        if let Err(e) = command.validate() {
            crate::debug::failed(format!("command from player {player} refused: {e}"));
            continue;
        }
        crate::debug::line(format!("[cmd] player {player}: {}", command.describe()));
        apply_time(command, &mut vtime);
    }
}

pub fn apply_fleet_commands(
    mut cmds: EventReader<GameCommand>,
    mut fleet: ResMut<Fleet>,
    mut eco: ResMut<Economy>,
    catalog: Res<Catalog>,
    mut market: ResMut<Market>,
    mut stock: ResMut<Stock>,
    ext: Res<ExtDepots>,
    clock: Res<GameClock>,
    real: Res<Time<Real>>,
    me: Res<LocalPlayer>,
    mut out: EventWriter<Outcome>,
) {
    for GameCommand {
        player, command, ..
    } in cmds.read()
    {
        if command.validate().is_err() {
            continue;
        }
        let reply = {
            let mut w = FleetWorld {
                fleet: &mut fleet,
                eco: &mut eco,
                catalog: &catalog,
                market: &mut market,
                stock: &mut stock,
                ext_depots: ext.list.len(),
                now: clock.abs,
            };
            w.apply(command)
        };
        let Some(reply) = reply else { continue };
        // Messages and selections belong to the player who asked.
        if *player == me.0 {
            if let Some(text) = reply.say {
                eco.say(&real, text);
            }
        }
        if let Some(after) = reply.after {
            out.write(Outcome {
                player: *player,
                after,
            });
        }
    }
}

pub fn apply_line_commands(
    mut cmds: EventReader<GameCommand>,
    map: Res<MapData>,
    depot: Res<DepotSite>,
    mut lines: ResMut<Lines>,
    mut fleet: ResMut<Fleet>,
    mut roster: ResMut<Roster>,
    staff: Res<Staff>,
    catalog: Res<Catalog>,
    mut eco: ResMut<Economy>,
    real: Res<Time<Real>>,
    me: Res<LocalPlayer>,
    mut edit: ResMut<LineEdit>,
    mut fin: ResMut<Finance>,
    mut buses: Query<&mut Bus>,
    mut out: EventWriter<Outcome>,
) {
    for GameCommand {
        player, command, ..
    } in cmds.read()
    {
        if command.validate().is_err() {
            continue;
        }
        let (reply, retire) = {
            let mut w = LineWorld {
                map: &map,
                depot: &depot,
                lines: &mut lines,
                fleet: &mut fleet,
                roster: &mut roster,
                staff: &staff,
                catalog: &catalog,
                retire: Vec::new(),
            };
            let reply = w.apply(command);
            (reply, w.retire)
        };
        let Some(reply) = reply else { continue };
        for id in retire {
            for mut bus in buses.iter_mut().filter(|b| b.fleet == id) {
                bus.retire = true;
            }
        }
        // The open windows redraw from these counters.
        match command {
            Command::ShiftStopDue { .. }
            | Command::ToggleTerminus { .. }
            | Command::EstimateDue { .. }
            | Command::ClearStopRules { .. } => edit.version += 1,
            Command::StepFare { .. } | Command::StepFareAll { .. } => fin.version += 1,
            _ => {}
        }
        if *player == me.0 {
            if let Some(text) = reply.say {
                eco.say(&real, text);
            }
        }
        if let Some(after) = reply.after {
            out.write(Outcome {
                player: *player,
                after,
            });
        }
    }
}

/// A map marker of one of the player's own stations has to appear or go away.
#[derive(Event, Clone, Debug)]
pub enum MarkerChange {
    Add(usize, Vec2),
    Remove(usize),
}

/// The data that depot and map commands change.
#[derive(SystemParam)]
pub struct MapWorld<'w> {
    fleet: ResMut<'w, Fleet>,
    research: Res<'w, Research>,
    ext: ResMut<'w, ExtDepots>,
    map: ResMut<'w, MapData>,
    main: Res<'w, DepotSite>,
    session: Res<'w, Session>,
    st: ResMut<'w, Stations>,
    up: ResMut<'w, StopUpgrades>,
    queues: ResMut<'w, StopQueues>,
    weights: ResMut<'w, DestWeights>,
    card: ResMut<'w, StopCard>,
    lines: Res<'w, Lines>,
}

pub fn apply_build_commands(
    mut cmds: EventReader<GameCommand>,
    mut w: MapWorld,
    mut eco: ResMut<Economy>,
    real: Res<Time<Real>>,
    me: Res<LocalPlayer>,
    mut out: EventWriter<Outcome>,
    mut markers: EventWriter<MarkerChange>,
) {
    for GameCommand {
        player, command, ..
    } in cmds.read()
    {
        if command.validate().is_err() {
            continue;
        }
        let (reply, new_markers, gone_markers, lookups) = {
            let mut bw = BuildWorld {
                fleet: &mut w.fleet,
                eco: &mut eco,
                research: &w.research,
                ext: &mut w.ext,
                map: &mut w.map,
                main: &w.main,
                city: crate::net::short_name(&w.session.place),
                st: &mut w.st,
                up: &mut w.up,
                queues: &mut w.queues,
                weights: &mut w.weights,
                renames: &mut w.card.renames,
                lines: &w.lines,
                new_markers: Vec::new(),
                gone_markers: Vec::new(),
                lookups: Vec::new(),
            };
            let reply = bw.apply(command);
            (reply, bw.new_markers, bw.gone_markers, bw.lookups)
        };
        let Some(reply) = reply else { continue };
        for k in lookups {
            crate::extdepot::start_lookup(&w.ext, k, &w.map);
        }
        for (i, pos) in new_markers {
            markers.write(MarkerChange::Add(i, pos));
        }
        for i in gone_markers {
            markers.write(MarkerChange::Remove(i));
        }
        // The stop card redraws from its version counter.
        w.card.version += 1;
        if *player == me.0 {
            if let Some(text) = reply.say {
                eco.say(&real, text);
            }
        }
        if let Some(after) = reply.after {
            out.write(Outcome {
                player: *player,
                after,
            });
        }
    }
}

/// Puts the map markers of the player's own stations where the rules say.
pub fn sync_markers(
    mut changes: EventReader<MarkerChange>,
    mut commands: Commands,
    icons: Res<Icons>,
    markers: Query<(Entity, &StopMarker)>,
) {
    for change in changes.read() {
        match change {
            MarkerChange::Add(i, pos) => {
                crate::stations::spawn_marker(&mut commands, *i, *pos, &icons)
            }
            MarkerChange::Remove(i) => {
                for (e, m) in &markers {
                    if m.0 == *i {
                        commands.entity(e).despawn();
                    }
                }
            }
        }
    }
}

pub fn apply_staff_commands(
    mut cmds: EventReader<GameCommand>,
    mut staff: ResMut<Staff>,
    mut crew: ResMut<Crew>,
    mut insp: ResMut<Inspectors>,
    ext: Res<ExtDepots>,
    mut fin: ResMut<Finance>,
    mut eco: ResMut<Economy>,
    real: Res<Time<Real>>,
    me: Res<LocalPlayer>,
) {
    for GameCommand {
        player, command, ..
    } in cmds.read()
    {
        if command.validate().is_err() {
            continue;
        }
        let reply = StaffWorld {
            staff: &mut staff,
            crew: &mut crew,
            insp: &mut insp,
            ext: &ext,
        }
        .apply(command);
        let Some(reply) = reply else { continue };
        if matches!(command, Command::ChangeInspectors(_)) {
            fin.version += 1;
        }
        if *player == me.0 {
            if let Some(text) = reply.say {
                eco.say(&real, text);
            }
        }
    }
}

/// Loans, contracts, researches and map tiles.
#[allow(clippy::too_many_arguments)]
pub fn apply_money_commands(
    mut cmds: EventReader<GameCommand>,
    mut eco: ResMut<Economy>,
    mut fin: ResMut<Finance>,
    mut research: ResMut<crate::research::Research>,
    mut con: ResMut<crate::contracts::Contracts>,
    mut exp: ResMut<crate::research::Expansion>,
    session: Res<crate::save::Session>,
    clock: Res<crate::GameClock>,
    fleet: Res<Fleet>,
    up: Res<crate::stopup::StopUpgrades>,
    stations: Res<crate::stations::Stations>,
    ext: Res<ExtDepots>,
    company: Res<crate::company::Company>,
    real: Res<Time<Real>>,
    me: Res<LocalPlayer>,
) {
    for GameCommand {
        player, command, ..
    } in cmds.read()
    {
        if command.validate().is_err() {
            continue;
        }
        let reply = match command {
            Command::CancelTiles => {
                crate::net::cancel_download();
                None
            }
            Command::RetryTiles => {
                if matches!(exp.state, crate::research::ExpState::Error(_)) {
                    exp.state = crate::research::ExpState::Idle;
                    research.version += 1;
                }
                None
            }
            _ => {
                let overhead = stations.monthly_cost() + ext.monthly_cost() + up.monthly_cost();
                let ctx =
                    crate::contracts::Ctx::new(&fin, fleet.buses.len(), up.levels.len(), overhead);
                MoneyWorld {
                    eco: &mut eco,
                    fin: &mut fin,
                    research: &mut research,
                    con: &mut con,
                    mode: session.mode,
                    now: clock.abs,
                    tiles_idle: matches!(exp.state, crate::research::ExpState::Idle),
                    company: &company.name,
                    ctx,
                }
                .apply(command)
            }
        };
        if let (Some(text), true) = (reply.and_then(|r| r.say), *player == me.0) {
            eco.say(&real, text);
        }
    }
}

/// Social posts and the drawn signature.
#[allow(clippy::too_many_arguments)]
pub fn apply_company_commands(
    mut cmds: EventReader<GameCommand>,
    mut company: ResMut<crate::company::Company>,
    mut feed: ResMut<crate::social::Feed>,
    mut eco: ResMut<Economy>,
    mut fin: ResMut<Finance>,
    mut images: ResMut<Assets<Image>>,
    reviews: Res<crate::reviews::Reviews>,
    clock: Res<crate::GameClock>,
    real: Res<Time<Real>>,
    me: Res<LocalPlayer>,
) {
    for GameCommand {
        player, command, ..
    } in cmds.read()
    {
        if command.validate().is_err() {
            continue;
        }
        let mut w = CompanyWorld {
            company: &mut company,
            feed: &mut feed,
            eco: &mut eco,
            score: reviews.score,
            day: clock.day(),
            new_signature: false,
        };
        let Some(reply) = w.apply(command) else {
            continue;
        };
        let fresh = w.new_signature;
        if fresh {
            let px = company.signature.clone();
            company.sig_handle = Some(crate::studio::canvas_image(&mut images, &px, true));
        }
        match command {
            Command::SocialPost => feed.version += 1,
            _ => fin.version += 1,
        }
        if *player == me.0 {
            if let Some(text) = reply.say {
                eco.say(&real, text);
            }
        }
    }
}

/// Screen-only follow-ups of this player's own commands.
pub fn follow_outcomes(
    mut outcomes: EventReader<Outcome>,
    me: Res<LocalPlayer>,
    mut selected: ResMut<Selected>,
    mut stock: ResMut<Stock>,
    mut tool: ResMut<Tool>,
    mut draft: ResMut<Draft>,
    mut meta: ResMut<DraftMeta>,
    mut ext: ResMut<ExtDepots>,
    mut card: ResMut<StopCard>,
) {
    for o in outcomes.read() {
        if o.player != me.0 {
            continue;
        }
        match &o.after {
            After::Select(id) => selected.0 = *id,
            After::LineCreated => {
                draft.0.clear();
                *meta = DraftMeta::default();
                *tool = Tool::Idle;
            }
            After::ExtBuilt => {
                ext.placing = false;
                ext.open = true;
                ext.version += 1;
            }
            After::ExtRenamed => {
                ext.renaming = None;
                ext.buf.clear();
                ext.version += 1;
            }
            After::StationBuilt(i) => draft.0.push(crate::planner::Wp::Stop(*i)),
            After::StopRenamed => {
                card.edit = None;
                card.version += 1;
            }
            After::StopDemolished => {
                card.open = None;
                card.version += 1;
            }
            After::PartsOrdered => {
                stock.draft = [0; crate::stock::KINDS];
                stock.version += 1;
            }
        }
    }
}

pub struct CommandsPlugin;

impl Plugin for CommandsPlugin {
    fn build(&self, app: &mut App) {
        app.add_event::<GameCommand>()
            .add_event::<Outcome>()
            .add_event::<MarkerChange>()
            .init_resource::<LocalPlayer>()
            .init_resource::<crate::online::Online>()
            .add_systems(
                Update,
                (
                    divert,
                    route_actions,
                    apply_commands,
                    apply_fleet_commands,
                    apply_line_commands,
                    apply_staff_commands,
                    apply_build_commands,
                    apply_money_commands,
                    apply_company_commands,
                    sync_markers,
                    follow_outcomes,
                )
                    .chain(),
            );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::{builtin_specs, Item};

    struct Rig {
        buy: BuyState,
        market: Market,
        catalog: Catalog,
        fleet: Fleet,
        drawing: bool,
        waypoints: Vec<Waypoint>,
    }

    impl Rig {
        fn new() -> Self {
            Rig {
                buy: BuyState::default(),
                market: Market::default(),
                catalog: Catalog(builtin_specs()),
                fleet: Fleet::default(),
                drawing: false,
                waypoints: Vec::new(),
            }
        }
        fn command(&self, a: Action, paused: bool) -> Option<Command> {
            let ctx = RouteCtx {
                paused,
                buy: &self.buy,
                market: &self.market,
                catalog: &self.catalog,
                fleet: &self.fleet,
                draft: [2; crate::stock::KINDS],
                ext_depots: 0,
                drawing: self.drawing,
                waypoints: self.waypoints.clone(),
                line_name: None,
                line_interval: Some(20),
                edit_line: Some(1),
                tt_line: None,
                staff_site: 0,
                worker_depots: vec![(70001, 0)],
            };
            command_for(&a, &ctx)
        }
    }

    #[test]
    fn clicks_become_commands() {
        let r = Rig::new();
        assert_eq!(
            r.command(Action::Pause, false),
            Some(Command::SetPaused(true))
        );
        assert_eq!(
            r.command(Action::Pause, true),
            Some(Command::SetPaused(false))
        );
        assert_eq!(
            r.command(Action::Speed(2), false),
            Some(Command::SetSpeed(2))
        );
        assert_eq!(r.command(Action::NewLine, false), None);
        assert_eq!(r.command(Action::Sell(4), false), Some(Command::SellBus(4)));
        assert_eq!(
            r.command(Action::PartOrder, false),
            Some(Command::OrderParts {
                units: vec![2; crate::stock::KINDS]
            })
        );
        // Unknown catalog entries and used offers produce nothing.
        assert_eq!(r.command(Action::Buy(9999), false), None);
        assert_eq!(r.command(Action::BuyUsed(3), false), None);
    }

    #[test]
    fn the_buy_menu_travels_inside_the_command() {
        let mut r = Rig::new();
        r.buy.qty = 4;
        r.buy.paint = 1;
        r.buy.pattern = 2;
        r.buy.equipment = 0b11;
        let Some(Command::BuyBus {
            spec,
            qty,
            home,
            equipment,
            paint,
        }) = r.command(Action::Buy(1), false)
        else {
            panic!("expected a buy command");
        };
        assert_eq!((spec, qty, home, equipment), (1, 4, 0, 0b11));
        let paint = paint.expect("custom paint");
        assert_eq!(paint.pattern, 2);
        // Factory paint stays `None`.
        r.buy = BuyState::default();
        let Some(Command::BuyBus { paint, .. }) = r.command(Action::Buy(0), false) else {
            panic!();
        };
        assert_eq!(paint, None);
        // A home that does not exist falls back to the main depot.
        r.buy.home = 5;
        let Some(Command::BuyBus { home, .. }) = r.command(Action::Buy(0), false) else {
            panic!();
        };
        assert_eq!(home, 0);
        assert!(r.fleet.buses.is_empty());
    }

    #[test]
    fn time_commands_change_the_clock() {
        let mut t = Time::<Virtual>::default();
        assert!(apply_time(&Command::SetPaused(true), &mut t));
        assert!(t.is_paused());
        apply_time(&Command::SetSpeed(3), &mut t);
        assert!(!t.is_paused());
        assert!((t.relative_speed() - 3.0).abs() < 1e-6);
        apply_time(&Command::SetPaused(false), &mut t);
        assert!(!t.is_paused());
        assert!(!apply_time(&Command::SellBus(1), &mut t));
    }

    fn app() -> App {
        let map = crate::linecmd::test_map();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_event::<UiAction>()
            .init_resource::<BuyState>()
            .init_resource::<Market>()
            .init_resource::<Fleet>()
            .init_resource::<Stock>()
            .init_resource::<ExtDepots>()
            .init_resource::<GameClock>()
            .init_resource::<Economy>()
            .init_resource::<Selected>()
            .init_resource::<Tool>()
            .init_resource::<Draft>()
            .init_resource::<DraftMeta>()
            .init_resource::<LineEdit>()
            .init_resource::<TimetableUi>()
            .init_resource::<Lines>()
            .init_resource::<Roster>()
            .init_resource::<Staff>()
            .init_resource::<Finance>()
            .init_resource::<Crew>()
            .init_resource::<Inspectors>()
            .init_resource::<StaffView>()
            .init_resource::<crate::stations::Stations>()
            .init_resource::<crate::stopup::StopUpgrades>()
            .init_resource::<crate::stopcard::StopCard>()
            .init_resource::<crate::research::Research>()
            .init_resource::<crate::research::Expansion>()
            .init_resource::<crate::social::Feed>()
            .init_resource::<crate::reviews::Reviews>()
            .init_resource::<Assets<Image>>()
            .init_resource::<crate::contracts::Contracts>()
            .insert_resource(crate::company::Company {
                name: "Acme".into(),
                ..Default::default()
            })
            .init_resource::<crate::DestWeights>()
            .insert_resource(crate::render::Icons {
                stop: Default::default(),
                badge: Default::default(),
                landmarks: vec![],
            })
            .insert_resource(crate::StopQueues::new(&map.stops))
            .insert_resource(crate::save::Session {
                mode: Default::default(),
                place: crate::net::Place {
                    osm_type: "relation".into(),
                    osm_id: 1,
                    display_name: "Testville".into(),
                },
                extra: vec![],
                tile_origin: None,
                tiles: vec![],
            })
            .insert_resource(crate::linecmd::test_depot(&map))
            .insert_resource(map)
            .insert_resource(Catalog(crate::fleet::builtin_specs()))
            .add_plugins(CommandsPlugin);
        app
    }

    #[test]
    fn the_whole_path_runs_in_an_app() {
        let mut app = app();
        app.world_mut().send_event(UiAction(Action::Speed(3)));
        app.update();
        let t = app.world().resource::<Time<Virtual>>();
        assert!((t.relative_speed() - 3.0).abs() < 1e-6);
        app.world_mut().send_event(UiAction(Action::Pause));
        app.update();
        assert!(app.world().resource::<Time<Virtual>>().is_paused());
        app.world_mut().send_event(UiAction(Action::Pause));
        app.update();
        assert!(!app.world().resource::<Time<Virtual>>().is_paused());
    }

    #[test]
    fn buying_through_the_whole_path_selects_the_bus() {
        let mut app = app();
        {
            let mut f = app.world_mut().resource_mut::<Fleet>();
            assert!(f.place(Item::Stand, 5, 0));
        }
        app.world_mut().send_event(UiAction(Action::Buy(0)));
        app.update();
        let f = app.world().resource::<Fleet>();
        assert_eq!(f.buses.len(), 1);
        let id = f.buses[0].id;
        assert_eq!(app.world().resource::<Selected>().0, Some(id));
        assert!(app.world().resource::<Economy>().money < crate::START_MONEY);
    }

    #[test]
    fn commands_of_another_player_do_not_touch_my_screen() {
        let mut app = app();
        {
            let mut f = app.world_mut().resource_mut::<Fleet>();
            assert!(f.place(Item::Stand, 5, 0));
        }
        app.world_mut().send_event(GameCommand {
            remote: false,
            player: 3,
            command: Command::BuyBus {
                spec: 0,
                qty: 1,
                home: 0,
                equipment: 0,
                paint: None,
            },
        });
        app.update();
        assert_eq!(app.world().resource::<Fleet>().buses.len(), 1);
        assert_eq!(app.world().resource::<Selected>().0, None);
        assert!(app.world().resource::<Economy>().msg.is_empty());
    }

    #[test]
    fn a_bad_command_is_refused() {
        let mut app = app();
        app.world_mut().send_event(GameCommand {
            remote: false,
            player: 5,
            command: Command::SetSpeed(99),
        });
        app.world_mut().send_event(GameCommand {
            remote: false,
            player: 5,
            command: Command::BuyBus {
                spec: 0,
                qty: 99,
                home: 0,
                equipment: 0,
                paint: None,
            },
        });
        app.update();
        let t = app.world().resource::<Time<Virtual>>();
        assert!((t.relative_speed() - 1.0).abs() < 1e-6);
        assert!(app.world().resource::<Fleet>().buses.is_empty());
    }

    #[test]
    fn drawing_and_finishing_a_line_goes_through_the_command_layer() {
        let mut app = app();
        app.world_mut().send_event(UiAction(Action::NewLine));
        // The planner draws the line: three stops of the map.
        {
            let mut d = app.world_mut().resource_mut::<Draft>();
            d.0 = vec![
                crate::planner::Wp::Stop(0),
                crate::planner::Wp::Stop(1),
                crate::planner::Wp::Stop(2),
            ];
        }
        *app.world_mut().resource_mut::<Tool>() = Tool::Drawing;
        app.world_mut().send_event(UiAction(Action::Finish));
        app.update();
        assert_eq!(app.world().resource::<Lines>().0.len(), 1);
        // The screen went back to normal for this player.
        assert_eq!(*app.world().resource::<Tool>(), Tool::Idle);
        assert!(app.world().resource::<Draft>().0.is_empty());
    }

    #[test]
    fn finishing_with_less_than_two_stops_only_complains() {
        let mut app = app();
        *app.world_mut().resource_mut::<Tool>() = Tool::Drawing;
        app.world_mut().resource_mut::<Draft>().0 = vec![crate::planner::Wp::Stop(0)];
        app.world_mut().send_event(UiAction(Action::Finish));
        app.update();
        assert!(app.world().resource::<Lines>().0.is_empty());
        assert_eq!(*app.world().resource::<Tool>(), Tool::Drawing);
        assert!(app
            .world()
            .resource::<Economy>()
            .msg
            .contains("at least 2 stops"));
    }

    #[test]
    fn fares_move_through_the_whole_path() {
        let mut app = app();
        *app.world_mut().resource_mut::<Tool>() = Tool::Drawing;
        app.world_mut().resource_mut::<Draft>().0 = vec![
            crate::planner::Wp::Stop(0),
            crate::planner::Wp::Stop(1),
            crate::planner::Wp::Stop(2),
        ];
        app.world_mut().send_event(UiAction(Action::Finish));
        app.update();
        let f = app.world().resource::<Lines>().0[0].fare;
        app.world_mut().send_event(UiAction(Action::FareAll(1)));
        app.update();
        assert!(app.world().resource::<Lines>().0[0].fare > f);
    }

    #[test]
    fn staff_clicks_become_commands() {
        let r = Rig::new();
        let cmd = |a, depots: Vec<(u32, usize)>| {
            let ctx = RouteCtx {
                paused: false,
                buy: &r.buy,
                market: &r.market,
                catalog: &r.catalog,
                fleet: &r.fleet,
                draft: [0; crate::stock::KINDS],
                ext_depots: 2,
                drawing: false,
                waypoints: vec![],
                line_name: None,
                line_interval: None,
                edit_line: None,
                tt_line: None,
                staff_site: 7,
                worker_depots: depots,
            };
            command_for(&a, &ctx)
        };
        // Drivers and workers share the Hire/Fire buttons; the id tells them apart.
        assert_eq!(cmd(Action::Hire(3), vec![]), Some(Command::HireDriver(3)));
        assert_eq!(cmd(Action::Fire(3), vec![]), Some(Command::FireDriver(3)));
        let w = crate::crew::ID_BASE + 1;
        // The chosen depot is limited to the depots that exist (main + 2 external).
        assert_eq!(
            cmd(Action::Hire(w), vec![]),
            Some(Command::HireWorker { id: w, depot: 2 })
        );
        assert_eq!(cmd(Action::Fire(w), vec![]), Some(Command::FireWorker(w)));
        // "Move" goes to the next depot and wraps round to the main depot.
        assert_eq!(
            cmd(Action::CrewMove(w), vec![(w, 1)]),
            Some(Command::MoveWorker { id: w, depot: 2 })
        );
        assert_eq!(
            cmd(Action::CrewMove(w), vec![(w, 2)]),
            Some(Command::MoveWorker { id: w, depot: 0 })
        );
        assert_eq!(cmd(Action::CrewMove(w), vec![]), None);
        assert_eq!(
            cmd(Action::CrewEnd(1, -1), vec![]),
            Some(Command::ShiftWorkHours {
                role: 1,
                end: true,
                steps: -1
            })
        );
        assert_eq!(
            cmd(Action::InspectorHire(-1), vec![]),
            Some(Command::ChangeInspectors(-1))
        );
    }

    #[test]
    fn hiring_through_the_whole_path_tells_only_the_asker() {
        let mut app = app();
        app.world_mut()
            .resource_mut::<Staff>()
            .candidates
            .push(crate::ops::Driver {
                id: 5,
                name: "Sara".into(),
                skill: 3,
                shift: crate::ops::Shift::Early,
                wage: 10.0,
                bus: None,
            });
        app.world_mut().send_event(UiAction(Action::Hire(5)));
        app.update();
        assert_eq!(app.world().resource::<Staff>().drivers.len(), 1);
        assert!(app.world().resource::<Economy>().msg.contains("Sara hired"));
        // Another player's command changes the company but not my message line.
        app.world_mut().resource_mut::<Economy>().msg.clear();
        app.world_mut().send_event(GameCommand {
            remote: false,
            player: 2,
            command: Command::ChangeInspectors(1),
        });
        app.update();
        assert_eq!(app.world().resource::<Inspectors>().own, 1);
        assert!(app.world().resource::<Economy>().msg.is_empty());
    }

    #[test]
    fn building_a_station_through_the_whole_path_adds_the_stop_and_marker() {
        let mut app = app();
        let before = app.world().resource::<MapData>().stops.len();
        let at = {
            let m = app.world().resource::<MapData>();
            m.graph
                .node_indices()
                .map(|n| m.graph[n])
                .find(|p| m.stops.iter().all(|s| s.pos.distance(*p) > 45.0))
                .unwrap()
        };
        app.world_mut().send_event(GameCommand {
            remote: false,
            player: 0,
            command: Command::BuildStation { x: at.x, y: at.y },
        });
        app.update();
        assert_eq!(app.world().resource::<MapData>().stops.len(), before + 1);
        let mut q = app.world_mut().query::<&StopMarker>();
        assert_eq!(q.iter(app.world()).filter(|m| m.0 == before).count(), 1);
        assert!(app.world().resource::<Economy>().money < crate::START_MONEY);
    }

    #[test]
    fn loans_and_research_through_the_whole_path() {
        let mut app = app();
        let money = app.world().resource::<Economy>().money;
        app.world_mut().send_event(UiAction(Action::TakeLoan(0)));
        app.update();
        assert_eq!(app.world().resource::<Finance>().loans.len(), 1);
        assert!(app.world().resource::<Economy>().money > money);
        app.world_mut()
            .send_event(UiAction(Action::StartResearch(0)));
        app.update();
        assert!(app
            .world()
            .resource::<crate::research::Research>()
            .active
            .is_some());
        // The same click again changes nothing (one research at a time).
        let money = app.world().resource::<Economy>().money;
        app.world_mut()
            .send_event(UiAction(Action::StartResearch(1)));
        app.update();
        assert_eq!(app.world().resource::<Economy>().money, money);
        // Another player's command does not put its message on my screen.
        app.world_mut().send_event(GameCommand {
            remote: false,
            player: 1,
            command: Command::RepayLoan(0),
        });
        app.update();
        assert!(app.world().resource::<Finance>().loans.is_empty());
    }

    #[test]
    fn posting_and_signing_through_the_whole_path() {
        let mut app = app();
        app.world_mut().send_event(UiAction(Action::SocialPost));
        app.update();
        assert_eq!(app.world().resource::<crate::social::Feed>().followers, 8);
        // The drawn signature arrives as runs and gets a texture.
        let px = vec![0u8; busmanager_proto::SIGNATURE_W * busmanager_proto::SIGNATURE_H * 4];
        let runs = busmanager_proto::rle_encode(&px).unwrap();
        app.world_mut().send_event(GameCommand {
            remote: false,
            player: 0,
            command: Command::SetSignature { runs },
        });
        app.update();
        let c = app.world().resource::<crate::company::Company>();
        assert!(c.sign_drawn && c.sig_handle.is_some());
        app.world_mut()
            .send_event(UiAction(Action::SignatureMode(0)));
        app.update();
        assert!(!app.world().resource::<crate::company::Company>().sign_drawn);
    }
}
