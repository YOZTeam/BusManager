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
//! Migrated so far: pause and speed. The rest of the actions move over group by group.

use crate::ui::{Action, UiAction};
use bevy::prelude::*;
use busmanager_proto::{Command, PlayerId};

/// A command that is ready to run, with the player who asked for it.
#[derive(Event, Clone, Debug)]
pub struct GameCommand {
    pub player: PlayerId,
    pub command: Command,
}

/// Which player this game is. Always 0 until a server assigns numbers.
#[derive(Resource, Default)]
pub struct LocalPlayer(pub PlayerId);

/// The command a click or key stands for, if it changes the shared game.
/// `paused` is the current state: the pause button is a toggle for the player, but the command
/// says what the clock should become, so a repeated message does no harm.
pub fn command_for(action: &Action, paused: bool) -> Option<Command> {
    match action {
        Action::Pause => Some(Command::SetPaused(!paused)),
        Action::Speed(n) => Some(Command::SetSpeed(*n)),
        _ => None,
    }
}

/// Runs a time command on the shared clock.
pub fn apply_time(command: &Command, vtime: &mut Time<Virtual>) -> bool {
    match command {
        Command::SetPaused(true) => vtime.pause(),
        Command::SetPaused(false) => vtime.unpause(),
        Command::SetSpeed(n) => {
            vtime.unpause();
            vtime.set_relative_speed(*n as f32);
        }
    }
    true
}

pub fn route_actions(
    mut actions: EventReader<UiAction>,
    vtime: Res<Time<Virtual>>,
    me: Res<LocalPlayer>,
    mut out: EventWriter<GameCommand>,
) {
    let mut paused = vtime.is_paused();
    for UiAction(a) in actions.read() {
        if let Some(command) = command_for(a, paused) {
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

pub struct CommandsPlugin;

impl Plugin for CommandsPlugin {
    fn build(&self, app: &mut App) {
        app.add_event::<GameCommand>()
            .init_resource::<LocalPlayer>()
            .add_systems(Update, (route_actions, apply_commands).chain());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_become_commands() {
        assert_eq!(
            command_for(&Action::Pause, false),
            Some(Command::SetPaused(true))
        );
        assert_eq!(
            command_for(&Action::Pause, true),
            Some(Command::SetPaused(false))
        );
        assert_eq!(
            command_for(&Action::Speed(2), false),
            Some(Command::SetSpeed(2))
        );
        assert_eq!(command_for(&Action::NewLine, false), None);
    }

    #[test]
    fn time_commands_change_the_clock() {
        let mut t = Time::<Virtual>::default();
        apply_time(&Command::SetPaused(true), &mut t);
        assert!(t.is_paused());
        apply_time(&Command::SetSpeed(3), &mut t);
        assert!(!t.is_paused());
        assert!((t.relative_speed() - 3.0).abs() < 1e-6);
        apply_time(&Command::SetPaused(false), &mut t);
        assert!(!t.is_paused());
    }

    #[test]
    fn the_whole_path_runs_in_an_app() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_event::<UiAction>()
            .add_plugins(CommandsPlugin);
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
    fn a_bad_command_is_refused() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_event::<UiAction>()
            .add_plugins(CommandsPlugin);
        app.world_mut().send_event(GameCommand {
            player: 5,
            command: Command::SetSpeed(99),
        });
        app.update();
        let t = app.world().resource::<Time<Virtual>>();
        assert!((t.relative_speed() - 1.0).abs() < 1e-6);
    }
}
