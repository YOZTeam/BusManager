# Dedicated server

`busmanager-server` is the program that hosts a co-op game. It has no window and needs no graphics card.

**Status (2026-12-12):** the server runs the real simulation. Start it with `--map <file>` and the players
share one company: every command (build, buy, hire, lines, loans, research, social posts ...) goes through
the same rules as in the game, the clock runs on the server and the first player is the Owner (kick,
lock selling buses). Without `--map` it is a lobby (chat and the shared clock only).

**Saving:** the game is saved to `<data folder>/autosave.json` every 5 minutes while people play, when the last
player leaves, on the console command `save` and when the server stops (the previous file is kept as
`autosave.json.bak`). On start the server continues from that file; a damaged file stops the server
instead of being overwritten.

**World snapshot:** a player who joins is sent the whole game (the same data as a save file, in pieces of
32 KiB, after the welcome), and everybody gets a fresh one every 10 seconds while something changed
(`--sync`). Clients put the pieces together with `SnapshotAssembler` from `busmanager-proto`.

**Not there yet:** the game cannot connect (no "Join a game" yet), there are no smaller updates between
snapshots, no map tile downloads, and the delivery vans are not simulated. Map tile commands are refused.

## Run it

Download `busmanager-server-<system>.tar.gz` (or `.zip` on Windows) from a release, or build it:

    cargo run --release -p busmanager-server -- --port 26500 --password secret

| Option | Environment | Default |
|---|---|---|
| `--port <n>` | `BM_PORT` | 26500 (TCP) |
| `--bind <address>` | `BM_BIND` | 0.0.0.0 |
| `--password <text>` | `BM_PASSWORD` | none |
| `--max-players <n>` | `BM_MAX_PLAYERS` | 8 (1 to 8) |
| `--name <text>` | `BM_NAME` | Bus Manager server |
| `--map <file>` | `BM_MAP` | none (lobby only) |
| `--mode <mode>` | `BM_MODE` | realistic (casual, realistic, sandbox) |
| `--company <text>` | `BM_COMPANY` | Co-op Buses |
| `--data <folder>` | `BM_DATA` | data |
| `--autosave <min>` | `BM_AUTOSAVE` | 5 (0 = only at the end) |
| `--sync <seconds>` | `BM_SYNC` | 10 (0 = only on join) |

The map is a `.osm.pbf` extract of a city or the Overpass `.json` file the game stores for the city you play.
Open the TCP port in your firewall or port forwarding. Console commands (type them, or send them from a
panel): `help`, `players`, `say <text>`, `kick <name>`, `pause`, `resume`, `speed <1-3>`, `save`, `stop`.
Ctrl-C and SIGTERM stop the server cleanly.

## Docker

    docker build -t busmanager-server .
    docker run -d -i -p 26500:26500 -e BM_PASSWORD=secret \
      -v $PWD/maps:/maps -v bm-data:/data -e BM_MAP=/maps/city.osm.pbf --name bm busmanager-server

Tagged releases are also pushed to `ghcr.io/yozteam/busmanager-server` by the Docker workflow.

## Pterodactyl

Import `server/pterodactyl/egg-bus-manager.json` (Nests > Import Egg). The install script downloads the
server from the GitHub release (`latest` or a tag in the *Version* variable). The panel's port becomes
`--port`; password, player limit, name, map file, mode and company are egg variables (upload the map to the server's file manager). The panel's *Stop* sends `stop`.

## Safety

* The server never trusts a client: every message is validated, bad frames close that connection only,
  at most 30 messages per second (burst 60) per player, a silent connection is dropped after 60 s
  (5 s before it says hello), and the password is compared in constant time.
* The traffic is **not encrypted** yet: do not reuse a password you use elsewhere.
* Nothing secret is stored in the server; webhook addresses never go into it.
