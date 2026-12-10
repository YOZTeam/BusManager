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

use crate::bus_menu::{BuyState, Market};
use crate::depot::Selected;
use crate::extdepot::ExtDepots;
use crate::fleet::{Catalog, Fleet};
use crate::fleetcmd::{After, FleetWorld};
use crate::ops::GameClock;
use crate::stock::Stock;
use crate::ui::{Action, UiAction};
use crate::Economy;
use bevy::prelude::*;
use busmanager_proto::{Command, PaintSpec, PlayerId};

/// A command that is ready to run, with the player who asked for it.
#[derive(Event, Clone, Debug)]
pub struct GameCommand {
    pub player: PlayerId,
    pub command: Command,
}

/// Which player this game is. Always 0 until a server assigns numbers.
#[derive(Resource, Default)]
pub struct LocalPlayer(pub PlayerId);

/// Everything `command_for` needs to know about the player's screen and the game.
pub struct RouteCtx<'a> {
    pub paused: bool,
    pub buy: &'a BuyState,
    pub market: &'a Market,
    pub catalog: &'a Catalog,
    pub fleet: &'a Fleet,
    pub draft: [u32; crate::stock::KINDS],
    pub ext_depots: usize,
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

pub fn route_actions(
    mut actions: EventReader<UiAction>,
    vtime: Res<Time<Virtual>>,
    me: Res<LocalPlayer>,
    buy: Res<BuyState>,
    market: Res<Market>,
    catalog: Res<Catalog>,
    fleet: Res<Fleet>,
    stock: Res<Stock>,
    ext: Res<ExtDepots>,
    mut out: EventWriter<GameCommand>,
) {
    let mut paused = vtime.is_paused();
    for UiAction(a) in actions.read() {
        let ctx = RouteCtx {
            paused,
            buy: &buy,
            market: &market,
            catalog: &catalog,
            fleet: &fleet,
            draft: stock.draft,
            ext_depots: ext.list.len(),
        };
        if let Some(command) = command_for(a, &ctx) {
            if let Command::SetPaused(p) = command {
                paused = p; // two clicks in one frame
            }
            // Single player: the "server" is this program and always agrees.
            out.write(GameCommand {
                player: me.0,
                command,
            });
        }
    }
}

pub fn apply_commands(mut cmds: EventReader<GameCommand>, mut vtime: ResMut<Time<Virtual>>) {
    for GameCommand { player, command } in cmds.read() {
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
    for GameCommand { player, command } in cmds.read() {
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

/// Screen-only follow-ups of this player's own commands.
pub fn follow_outcomes(
    mut outcomes: EventReader<Outcome>,
    me: Res<LocalPlayer>,
    mut selected: ResMut<Selected>,
    mut stock: ResMut<Stock>,
) {
    for o in outcomes.read() {
        if o.player != me.0 {
            continue;
        }
        match &o.after {
            After::Select(id) => selected.0 = *id,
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
            .init_resource::<LocalPlayer>()
            .add_systems(
                Update,
                (
                    route_actions,
                    apply_commands,
                    apply_fleet_commands,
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
    }

    impl Rig {
        fn new() -> Self {
            Rig {
                buy: BuyState::default(),
                market: Market::default(),
                catalog: Catalog(builtin_specs()),
                fleet: Fleet::default(),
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
            player: 5,
            command: Command::SetSpeed(99),
        });
        app.world_mut().send_event(GameCommand {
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
}
