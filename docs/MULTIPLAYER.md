# Co-op and multiplayer: the plan

## Decisions (2026-12-10)

- **First playable version: co-op**, one shared company (shared money, depot, fleet, lines). Competing
  companies come later (phase 4).
- **Hosting: dedicated server and "Host a game" from the menu.** Both use the same server code. Discord
  "Ask to join" is not in the first version.
- **Rights: everyone equal.** Every player can do everything; the Owner (first player) can kick
  players and lock actions (selling buses, spending above a limit).
- **Time: one shared clock.** Any player can pause or change speed; everybody sees who did it.

Status: **planning** (nothing of this is in the game yet). This page fixes the direction so the
work can be cut into small releases. Comments are welcome on Discord or in an issue.

## Goals

1. **Co-op**: 2-8 friends run one bus company together on one map (shared money, depot, fleet and lines).
2. **Multiplayer**: several companies compete in the same city (separate money, shared roads and stops;
   passengers choose between lines).
3. One **dedicated server** program that anyone can host: Windows, macOS, Linux, Docker and a
   Pterodactyl egg for game-server panels.
4. Friends can also play without a server: "Host a game" in the menu starts the same server inside
   the game for the host.

Not goals for now: public matchmaking, ranked play, voice chat.

## Architecture

**Authoritative server.** The server owns the simulation (time, money, buses, passengers, staff).
Clients send *commands* ("buy bus", "place stand", "edit line", "assign shift") and receive *state
changes*. No client is trusted: every command is checked on the server (enough money, allowed in the
mode, valid ids).

Why not lockstep? The simulation uses floating point and OSM-sized worlds; a deterministic lockstep
would break on the first rounding difference between Windows, macOS and Linux. State replication is
slower to build but safe across platforms.

**Crates** (the repo already is a Cargo workspace):

| Crate | Role |
|---|---|
| `busmanager-sim` (new) | The rules without graphics: time, economy, lines, shifts, passengers. Moved out of `game/` step by step. |
| `busmanager-proto` (new) | Command and state-change messages, version number, serialisation (`serde` + `postcard`). |
| `busmanager-server` (new) | Headless binary: loads a save, runs `sim`, talks to clients. Uses Bevy with `MinimalPlugins` only. |
| `game` | Client: draws what the server says, sends commands. Single player = a local server in the same process. |

Keeping single player on the same code path (a local server) means co-op is not a second game that
rots; every new feature is a command, so it works online automatically.

**Transport.** (Built as plain TCP with the length-prefixed frames of `busmanager-proto`: simpler, no extra libraries, and every panel gives a TCP port. WebSocket stays possible if a browser client ever matters.) Originally planned: WebSocket over TCP first (works through every panel, proxy and tunnel, simple to
debug), with an option for QUIC (UDP) later if latency matters. Default port **26500**. The server
sends a snapshot on join, then only changes, 10 times a second; the client interpolates bus movement.

**Map data.** The server and the clients each download OSM tiles themselves. The server sends only the
region id and tile list, and checks a hash so everybody has the same roads.

**Saves.** The server writes the normal save format plus the player list into its data folder; an
autosave every 5 minutes and when the last player leaves. A world can be opened in single player.

**Time.** The server runs the clock. Speed changes and pause are *votes* (co-op: any player can
pause; multiplayer: host setting).

**Players and rights.** Everyone has the same rights; the first player is the Owner, who can kick players and lock actions. A join code or password protects the server; an allow-list of names can be added.

**Mods.** The server lists its mods (name + hash); clients missing one are offered the download from the
mod's folder or refused with a clear message. Server and client must run the same **protocol version**;
a different one shows "Update the game / server" with the numbers.

**Safety.** Rate limit per connection, size limit per message, commands validated, no file paths or
scripts in messages, no webhook or secret ever in the client. Chat is text only and length-limited.

## Delivery in phases

| Phase | Result | Release |
|---|---|---|
| 0 | Extract `busmanager-sim`; every player action becomes a command (still single player). | 0.5.x |
| 1 | `busmanager-proto` + headless `busmanager-server` that loads a save; two clients on a LAN see the same buses. | beta |
| 2 | **Co-op**: shared company, roles, join by address/code, in-game "Host a game", chat, autosave. | 0.6 beta |
| 3 | Docker image, Pterodactyl egg, server config file, console commands (`say`, `kick`, `save`, `stop`). | 0.6 |
| 4 | **Multiplayer**: several companies, shared passenger market, scoreboard, per-company permissions. | 0.7 |
| 5 | Extras: spectators, replays, server list on the website, QUIC. | later |

Each phase is released on the Beta channel first (see Options > Update channel).

## Hosting

**Binary.** Release assets (same names as the game): `busmanager-server-windows-x86_64.zip`,
`busmanager-server-macos-<arch>.tar.gz`, `busmanager-server-linux-<arch>.tar.gz`. Start with
`busmanager-server --save world1 --port 26500 --password secret`. A `server.toml` next to it holds the
same settings plus `max_players`, `autosave_minutes`, `mods`.

**Docker.** `ghcr.io/yozteam/busmanager-server:<version>` (and `:latest`, `:beta`), data in `/data`,
port `26500/tcp`.

**Pterodactyl egg.** `egg-bus-manager.json` will be published next to the server release. Outline:

- Docker image: `ghcr.io/yozteam/busmanager-server:latest` (or the Pterodactyl "yolks" Debian image
  plus the install script below).
- Startup: `./busmanager-server --data /home/container --port {{SERVER_PORT}} --max-players {{MAX_PLAYERS}} --password "{{SERVER_PASSWORD}}"`
- Done string (`startup.done`): `Server ready`
- Stop command: `stop`
- Variables: `MAX_PLAYERS` (default 8), `SERVER_PASSWORD` (empty = open), `SAVE_NAME` (default `world`),
  `GAME_MODE` (casual / realistic / sandbox), `VERSION` (`latest` or a tag), `CHANNEL` (stable / beta).
- Install script: downloads `busmanager-server-linux-x86_64.tar.gz` from the GitHub release for `VERSION`
  (checks the `.sha256`), unpacks it into `/mnt/server`.
- One allocation = the game port.

The egg and the Docker image are tested on a real panel before the first public server beta.

## Phase 0 progress

Done (2026-12-10):
- `proto/` (`busmanager-proto`): protocol version, `Command`, `ClientMsg` / `ServerMsg`, size limits and
  validation, length-prefixed binary frames (`postcard`), a stream decoder. Tested, including random
  bytes (never a panic) and one-byte-at-a-time delivery.
- `game/src/commands.rs`: the route a click takes is now `UiAction -> Command -> GameCommand ->
  apply`. In single player the command runs at once for player 0.
- Group 1 **fleet** (2026-12-10): buy new / used, sell, service, repaint, upgrades, equipment, renew
  part, order parts. The rules are plain functions in `game/src/fleetcmd.rs` (tested without an app).
  Everything the buy menu had chosen (colours, amount, equipment, depot) now travels inside the command;
  second-hand offers have an id; messages and "select this bus" only reach the player who asked.

- Group 2 **lines and timetables** (2026-12-10): creating a line from its waypoints (the server rebuilds the
  route itself, the client never sends a finished route), buses on a line, first/last/interval, stop times
  and termini, depot and bus shifts, fixed drivers, bus groups, fares. Rules in `game/src/linecmd.rs`,
  tested on a small real road network. Drawing the line (clicking stops) stays on the player's screen
  until "Finish".

- Group 3 **staff** (2026-12-11): hire / fire drivers and workers, move a worker to another depot (the
  command names the target depot, so repeating it is harmless), work hours per role, own ticket
  inspectors. Rules in `game/src/staffcmd.rs`.

- Group 4 **depot and map** (2026-12-11): place / demolish depot items, expand the lot, external depots
  (build, add stands, rename), own stations (build, rename, demolish), stop upgrades (one / all). Mouse
  placement stays on the player's screen; the client sends the snapped position and the rules check it
  again (2 m tolerance, road, free spot, money, research). Rules in `game/src/buildcmd.rs`.

- Group 5 **money and research** (2026-12-11): bank loans (take / repay), contracts (sign, negotiate,
  decline, cancel), researches, map tiles (start, retry, cancel the download). Rules in
  `game/src/moneycmd.rs`. Picking a tile on the little map stays a screen choice. Sandbox research is
  free even with no money. The tile download itself still runs in the game; a server will run it.

- Group 6 **company** (2026-12-11): social feed posts and the drawn signature (choose, set, remove).
  The signature travels as runs of equal pixels (`rle_encode` / `rle_decode` in the proto crate, a
  normal signature is a few hundred bytes; a picture too detailed for one message is refused on the
  player's screen). Name and logo are chosen once when the game is created, so they are part of the game
  setup the host or server starts with, not commands. Rules in `game/src/companycmd.rs`.

**Phase 0, part 1 is done: all six command groups go through the command layer.**

### The `busmanager-sim` crate (stages 1 and 2 done, 2026-12-12)

`sim/` holds the rules and data without any window, renderer or UI (it depends only on `bevy_ecs`,
`bevy_math`, `bevy_color`, `bevy_time`, `bevy_app`, `bevy_asset` and `bevy_image`, so a server
without a graphics card can run it). Moved so far, with the game re-exporting them under the old paths:

- Data: map (`osm`), fleet and rooms (`fleet`), economy and waiting passengers (`core`), demand,
  lines (`lines`, `stoprules`), staff (`ops`, `crew`, `roster`), depots (`extdepot`, `stations`,
  `stopup`, `stock`), finance, contracts, inspectors, reviews, social feed, company, research,
  game modes and session, used-bus market, small helpers (`util`).
- Rules: the six command modules (`fleetcmd`, `linecmd`, `staffcmd`, `buildcmd`, `moneycmd`,
  `companycmd`) and the reply type (`reply`), with their tests.

Stage 2 (done, 2026-12-12): the systems that advance the game now live in `sim/` too: yard layout
(`layout`), dispatching, departures, layovers and the clock (`dispatch`), bus movement, boarding and
paying (`movement`), and the ticks for conditions, reviews, contracts, social feed, research, crew work
and inspectors. Buses no longer carry sprites in the simulation: the game attaches them afterwards
(`busvis::attach`), and inspector badges the same way (`badge_sync`), so a server spawns plain entities.

Still in `game/` by nature: drawing and UI, the delivery vans (`stock::dispatch_vans`, render), the map
tile downloads and the external-depot city lookup (network), loading and saving, and the apply systems
in `commands.rs` that also touch screens. The server will need its own versions of the downloads.

Still to move over, group by group (each group = a `Command` variant + an `apply` function + tests):
1. ~~Fleet: buy / buy used / sell, service, repaint, equipment, upgrades, part orders~~ (done)
2. ~~Lines and timetables: new line, buses on a line, times, stop rules, shifts, drivers, groups, fares~~ (done)
3. ~~Staff: hire / fire, work hours, depot of a worker, own inspectors~~ (done)
4. ~~Depot and map: build / demolish, expand lot, external depots, own stops, stop upgrades and names~~ (done)
5. ~~Money and research: loans, contracts, researches, tiles~~ (done)
6. ~~Company: signature, social posts~~ (done; name and logo are game setup)

After that the systems move too (stage 2), then the headless server.
UI-only actions (opening menus, tabs, pages, camera) never become commands.

## Open questions

- Passenger demand with several companies on the same stop: split by service quality, or first come?
- Co-op difficulty scaling with the number of players.
- How much of the map generation must be identical on the server and the clients (hash of the OSM tile
  set versus sending the road graph).
- Cross-play between operating systems is planned from the start; only the protocol version must match.


### The dedicated server (steps 1 to 3 done, 2026-12-13)

`dedicated/` = package `busmanager-server`: `room` (join rules, Owner, kick, selling lock, shared clock, chat,
console; no sockets, fully unit-tested), `net` (TCP threads, rate limit, timeouts) and `config`. It is a
lobby server plus (step 2) the simulation: `sim::host::Host` is a whole game without a window (all resources, the six command groups, and the same time systems as the game); `dedicated/src/world.rs` plugs it into the room with `--map`. A command's `Reply` now says `refused`, so only accepted commands are announced (a few refusals that answer with no text still look like successes, so clients must not rely on `Applied` for state). Step 3 (2026-12-13): save/load moved into `sim` (`savegame`: `SaveData`, `collect`, `restore`; the game keeps thin wrappers for missions, stop names and lost lines), the server saves and continues from `autosave.json`, and every joining player is sent the whole game as a chunked snapshot (`ServerMsg::Snapshot`, `SnapshotAssembler`), with a fresh one for everybody every `--sync` seconds while something changed. Still to do: (3b) smaller updates between snapshots, (3c) the game side: "Join a game" / "Host a game" that applies a snapshot to the game world, (4) encryption. (The earlier plan said:) state snapshots + changes to
clients and the client side in the game ("Join a game", "Host a game"), (4) encryption. Docker image, release
binaries and the Pterodactyl egg exist (`docs/SERVER.md`); the Docker image and egg are untested here.

### The game side (first version, 2026-12-15)

* Main menu > **Play online**: address, player name, password. **Join** connects; **Host my latest save** loads the newest save, starts the same server code inside the game (port 26500) and joins it.
* Joining: the server sends the world (a save). The game loads the same city (from its cache or a download, like Load Game), checks the map fingerprint against the server's and starts. Messages that arrive while it loads wait and are replayed at the start.
* Playing: every `Command` goes to the server (`route_actions`, and `divert` for commands written by other screens). The server's `Applied` comes back to everyone as `GameCommand { remote: true }`, so all games run the same rules. Refusals show as messages. The shared clock is applied the same way.
* Every later snapshot is compared with the running game (`SaveData::structure`: buses, lines, rooms, stations, research, staff counts and ids). Money follows the server. If the structure differs in two snapshots in a row, the game rebuilds itself from the snapshot the same way new map tiles reload it (loading screen, commands wait and replay). Small differences in running values (wear, queues) are not corrected until the structure drifts.
* If the connection drops, the game continues alone and says so. Going back to the main menu hangs up (and stops the game's own server).
* Not tested in a real window yet (only the state machine and the client against the real server are tested).

### Chat and players (2026-12-15)

Enter opens a chat line while connected; the corner box shows the players (Owner marked) and the last lines. Voice chat is an idea from Adam: it would be a separate channel next to the game connection (own UDP port, Opus audio, push-to-talk first, server relays or players connect peer to peer), and it does not change the command protocol. Not planned in detail yet.
