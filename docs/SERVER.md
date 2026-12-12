# Dedicated server

`busmanager-server` is the program that hosts a co-op game. It has no window and needs no graphics card.

**Status (2026-12-12): lobby server.** Players can join (name, optional password), see each other, chat,
share one clock (anybody can pause or change speed), and the first player is the Owner (kick players,
lock selling buses). The game world is **not hosted yet**: every other game command is answered with
"this server has no game world loaded yet". Loading a save and running the simulation in the server
is the next step (see `MULTIPLAYER.md`). The game itself cannot connect yet either.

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

Open the TCP port in your firewall or port forwarding. Console commands (type them, or send them from a
panel): `help`, `players`, `say <text>`, `kick <name>`, `pause`, `resume`, `speed <1-3>`, `stop`.
Ctrl-C and SIGTERM stop the server cleanly.

## Docker

    docker build -t busmanager-server .
    docker run -d -i -p 26500:26500 -e BM_PASSWORD=secret --name bm busmanager-server

Tagged releases are also pushed to `ghcr.io/yozteam/busmanager-server` by the Docker workflow.

## Pterodactyl

Import `server/pterodactyl/egg-bus-manager.json` (Nests > Import Egg). The install script downloads the
server from the GitHub release (`latest` or a tag in the *Version* variable). The panel's port becomes
`--port`; password, player limit and name are egg variables. The panel's *Stop* sends `stop`.

## Safety

* The server never trusts a client: every message is validated, bad frames close that connection only,
  at most 30 messages per second (burst 60) per player, a silent connection is dropped after 60 s
  (5 s before it says hello), and the password is compared in constant time.
* The traffic is **not encrypted** yet: do not reuse a password you use elsewhere.
* Nothing secret is stored in the server; webhook addresses never go into it.
