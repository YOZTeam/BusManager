<p align="center"><img src="docs/logo.png" alt="Bus Manager" width="420"></p>

<h3 align="center">Run a bus company on the real map of your own city</h3>

<p align="center">
  A free bus company management game on <b>real OpenStreetMap data</b>, built with Rust and Bevy.<br>
  Windows · macOS · Linux
</p>

<p align="center">
  <a href="https://github.com/YOZTeam/BusManager/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/YOZTeam/BusManager?include_prereleases&sort=semver&color=2e7d32"></a>
  <a href="https://github.com/YOZTeam/BusManager/actions/workflows/build.yml"><img alt="Build" src="https://img.shields.io/github/actions/workflow/status/YOZTeam/BusManager/build.yml?label=build"></a>
  <a href="https://github.com/YOZTeam/BusManager/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/YOZTeam/BusManager/ci.yml?label=tests"></a>
  <a href="https://github.com/YOZTeam/BusManager/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/YOZTeam/BusManager/total?color=2e7d32"></a>
  <a href="https://discord.gg/Ppx7u4g2Wt"><img alt="Discord" src="https://img.shields.io/discord/1573640143842058240?logo=discord&logoColor=white&label=discord&color=5865F2"></a>
  <a href="https://ko-fi.com/adamikhlef"><img alt="Ko-fi" src="https://img.shields.io/badge/Ko--fi-support-FF5E5B?logo=ko-fi&logoColor=white"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-555">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2021-b7410e?logo=rust&logoColor=white">
  <img alt="Bevy" src="https://img.shields.io/badge/Bevy-0.16-232326">
  <a href="https://github.com/YOZTeam/BusManager/pulls"><img alt="PRs welcome" src="https://img.shields.io/badge/PRs-welcome-brightgreen"></a>
</p>

<p align="center">
  <a href="https://busmanager.yoz-team.online">Website</a> ·
  <a href="#download">Download</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="ROADMAP.md">Roadmap</a> ·
  <a href="https://discord.gg/Ppx7u4g2Wt">Discord</a>
</p>

> **Status: early development.** The game is playable and changes quickly. Saves from older versions
> keep working; expect missing features and rough edges. Bugs are very welcome on the
> [issue tracker](https://github.com/YOZTeam/BusManager/issues).

<p align="center"><img src="docs/img/depot.jpg" alt="The 3D depot" width="820"></p>

## Features

**The map**
- Search any place on Earth. Roads, parks, water, the sea, buildings and landmarks come from
  OpenStreetMap and are downloaded inside the game. Update a city to the newest data at any time.
- An OSM-style map with German **H** bus stops, hospitals, stations, airports, stadiums, museums and
  monuments marked with icons.
- Grow beyond one city: research 10 km map tiles in four directions, each one downloads the city
  in that direction. Open external depots in other places.

**Lines, passengers and money**
- Plan lines by clicking stops and waypoints, or start from a real OSM bus route. Buses follow the
  real road network.
- Timetables, early / late / night shifts, drivers with different skills, a per-stop line editor
  with due times and terminus stops.
- Passengers have destinations and only board buses that take them there. Demand follows the time of
  day, nearby buildings and the stop's level.
- Finance with profit graphs, loans and a ticket price per line; contracts with suppliers and
  advertisers; reviews, reputation and a social media feed that bring or lose riders.
- Game modes: **Casual**, **Realistic** (with events) and **Sandbox**.

**Your depot, in 3D**
- Start with an empty lot. Place parking stands and rooms anywhere: fuel station, workshop, wash
  bay, break room, changing room and the **parts storage**. Expand the lot with research.
- Buses drive in from the street one after another, follow traffic rules in the yard and reverse
  into their bay. Staff walk around rooms and buses and work inside the buildings.
- A city around the depot with buildings, trees, traffic lights and cars, and a fence with an exit.
- Order parts: a delivery van drives in, unloads at the storage and leaves. Mechanics fit the parts.
- Four bus categories (minibus, solo, double-decker, articulated), equipment (IBIS, validators,
  Wi-Fi, ...), maintenance of seven parts per bus, ticket inspectors, and a **paint studio** for
  liveries and decals. Add your own buses as mods.

**Comfort**
- Graphics quality **Low / Medium / High / Ultra**, graphics API choice, interface size.
- English, French and Arabic, rebindable keys, saves and autosave, an in-game updater,
  Discord Rich Presence.

More screenshots and the full feature list are on the [website](https://busmanager.yoz-team.online).

## Download

Download the installer for your system from the
[latest release](https://github.com/YOZTeam/BusManager/releases/latest) and run it.

| System | File | Notes |
|---|---|---|
| Windows 10+ (x64) | `BusManager-Setup-windows-x64.exe` | Setup wizard with Start menu entry |
| Windows (ARM64) | `BusManager-Setup-windows-arm64.exe` | |
| macOS (Apple silicon) | `BusManager-Setup-macos-arm64.app.zip` | unzip and open; also `BusManager-macos-arm64-app.zip` (the game itself as an `.app`) |
| macOS (Intel) | `BusManager-Setup-macos-x64.app.zip` | also `BusManager-macos-x64-app.zip` |
| Linux (x64) | `BusManager-Setup-linux-x64.run` | Ubuntu and other distributions |
| Linux (ARM64) | `BusManager-Setup-linux-arm64.run` | |

Every release also has `SHA256SUMS.txt` (and a GPG signature `SHA256SUMS.txt.asc` when signing is
set up) to check your download. See [docs/SIGNING.md](docs/SIGNING.md).

## Install and update

The installer can **install**, **update**, **repair** and **uninstall** the game and creates a Start
menu / applications-menu shortcut. On Windows it is a standard Inno Setup wizard with an entry in
"Apps & features". Your saves and downloaded maps are kept when you uninstall (the Linux and macOS
installers can optionally delete the downloaded cities).

Installed copies check for a newer release on every launch and show the changelog with **Update now**
(a download bar, SHA-256 check, replace, restart) or **Remind me later**. Turn the check off in Options.

**Update channel** (Options): **Stable** (default) only offers finished releases. **Beta** also offers
pre-releases (versions like `0.5.0-beta.1`) before they come out, so you can test them; they may have bugs.
Switch back to Stable any time. The installer and the website always use the stable release.

On Linux make the installer runnable first: `chmod +x BusManager-Setup-linux-x64.run && ./BusManager-Setup-linux-x64.run`.
On macOS unzip `BusManager-Setup-macos-*.app.zip` and open the app (right-click, Open, the first time).

## Quick start

1. Start the game, choose **New Game**, give your company a name and logo, and pick a game mode.
2. Type a city name and pick the result. The map downloads once and is kept on your computer.
3. Click on the map to place your depot.
4. In the depot: **Build** stands, then the fuel station, workshop and wash bay (needed to service
   buses), then buy buses from the bus menu.
5. Press **N** on the map, click stops, press **Finish**, and set the timetable. Hire drivers in the
   Staff menu.

| Input | Action |
|---|---|
| Right / middle mouse drag, WASD, arrows | Move the view |
| Mouse wheel | Zoom |
| Tab or the Map / Depot buttons | Switch between map and 3D depot |
| N | New line (route planner) |
| Enter / Esc / Backspace | Finish, cancel, undo (in the planner) |
| Space, 1 / 2 / 3 | Pause, speed x1 / x2 / x3 (1 game hour = 6 real minutes at x1) |
| Esc | Open or close the pause menu |
| Click a room in the depot | Look inside (the parts storage has the order form) |

Keys can be changed in **Options → Keybinds**.

## Troubleshooting

| Problem | What to try |
|---|---|
| The game does not start or looks broken (black, flickering) | **Options → Graphics API**: switch Automatic → Vulkan → DirectX 12 (Windows) and restart. If a chosen API fails to start the game falls back to Automatic. |
| Low frame rate | **Options → Graphics quality**: Medium or Low. Turn VSync off. Save a report with **Options → Graphics report** and send it to us. |
| A map download stops or fails | The map servers are busy at times. The game tries several servers and retries; press the download again or wait a few minutes. Check your firewall allows the game to reach the internet. |
| New area has missing roads or buildings | Use **Update data** (main menu / save) to download it again. Half-finished downloads are detected and thrown away. |
| Landmarks or the sea are missing on an old city | Cities downloaded with older versions have no sea or landmark data until **Update data**. |
| macOS says the app cannot be opened | Right-click the app → **Open**. Signed and notarized builds need the signing secrets, see [docs/SIGNING.md](docs/SIGNING.md). |
| Windows SmartScreen warns about the setup | Choose **More info → Run anyway**; unsigned builds trigger this. |
| Linux build fails | Install the build libraries listed under [Building](#building-from-source). |

Files the game keeps (`<data>` is `%APPDATA%`, `~/Library/Application Support` or `~/.local/share`,
`<config>` is `%APPDATA%`, `~/Library/Application Support` or `~/.config`):

| What | Where |
|---|---|
| Saves | `<data>/BusManager/saves` |
| Downloaded maps | `<data>/BusManager/cache` |
| Settings, graphics report, balance log | `<config>/BusManager` |
| Bus mods | `<data>/BusManager/mods/buses/<name>/` (or `mods/buses/` next to the program) |

## Bus mods

Drop a folder into `mods/buses/<name>/` containing `model.glb` and `bus.json`. See
[`mods_example/buses/double-decker`](mods_example/buses/double-decker). Model convention: origin on the
ground below the bus centre, length along Z, front toward +Z, 1 unit = 1 metre. `bus.json` fields:
`name`, `capacity`, `price`, optional `category` (`minibus` / `solo` / `doubledecker` /
`articulated`, guessed from size when missing), `length`, `width`, `height`, `rotation_y`, `scale`.
Only glTF/GLB and JSON are accepted, never code.

## Building from source

```bash
cargo run --release -p busmanager             # the game
cargo run --release -p busmanager-installer   # the installer
cargo test --workspace                        # tests
cargo fmt --all                               # formatting (CI checks it)
```

Linux needs a few system libraries:

```bash
sudo apt-get install -y libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev \
  libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev
```

The installer downloads from GitHub Releases; set the repository when building it:
`BUSMANAGER_REPO=YOZTeam/BusManager cargo build --release -p busmanager-installer` (the workflows do this).

## Publishing a release

1. Bump `version` in the root `Cargo.toml` (`[workspace.package]`) and move the **Unreleased** entries of
   [CHANGELOG.md](CHANGELOG.md) under a new `## <version>` heading.
2. `git tag v<version> && git push --tags`. A **pre-release** is a version with a dash, for example
   `0.5.0-beta.1` in `Cargo.toml` and tag `v0.5.0-beta.1`: it is published as a GitHub pre-release, only
   players on the Beta channel are offered it, and the Discord post is marked Beta. The next
   `0.5.0-beta.2` counts as newer, and `0.5.0` is newer than all its betas.
3. The **Build** workflow builds all six systems and attaches the installers, the plain archives the
   in-game updater uses, the macOS `.app` zips and `SHA256SUMS.txt`.
4. The **VirusTotal scan** job scans every release file and adds the scan log (a table with a link to
   each full report) to the release text, if the `VT_API_KEY` secret is set. See
   [docs/VIRUSTOTAL.md](docs/VIRUSTOTAL.md).
5. The **Discord announcement** job posts a detailed embed (changes from the changelog, download
   links, checksums) to your Discord channel, if the `DISCORD_WEBHOOK_URL` secret is set. See
   [docs/DISCORD.md](docs/DISCORD.md).

| Workflow | When | What |
|---|---|---|
| CI | push, PR | tests on Linux x64/ARM64, Windows, macOS; formatting |
| PR checks | PR | project rules (English, filled description, no binaries), fmt, clippy, tests |
| PR test builds | PR | builds all six systems; download the artifacts from the run (7 days) |
| Close invalid PRs | PR opened | closes PRs from outside the team that are empty, not in English, off `main`, or touch `.github/` |
| Build | push to `main`, tags | all six systems; a `v*` tag publishes the release, scans it and announces it on Discord |
| VirusTotal scan | after a release, by hand | scans the release files, writes the log into the release text |
| Secrets scan | push, PR, weekly | gitleaks over the history and the files, see [docs/SECRETS.md](docs/SECRETS.md) |
| Security | push, PR, weekly | `cargo audit`, dependency review (CodeQL runs from GitHub's default setup) |
| Issue language | issue | closes issues not written in English |

## Documentation

| Document | What it is |
|---|---|
| [CHANGELOG.md](CHANGELOG.md) | Every change, version by version |
| [ROADMAP.md](ROADMAP.md) | What is planned, in order, and what is done |
| [CONTRIBUTING.md](CONTRIBUTING.md) | How to help: language, building, art, mods, pull requests |
| [SECURITY.md](SECURITY.md) | How to report a vulnerability |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) | How we treat each other |
| [WEBSITE.md](WEBSITE.md) | Putting the website (`docs/`) online |
| [docs/SIGNING.md](docs/SIGNING.md) | Code signing, notarization and checksums |
| [docs/GPU-CHECKS.md](docs/GPU-CHECKS.md) | Real-computer checks and balance data |
| [docs/DISCORD.md](docs/DISCORD.md) | The release announcement on Discord |
| [docs/VIRUSTOTAL.md](docs/VIRUSTOTAL.md) | The VirusTotal scan log in every release |
| [docs/SECRETS.md](docs/SECRETS.md) | The secrets scan and what to do when it finds something |
| [docs/MULTIPLAYER.md](docs/MULTIPLAYER.md) | Plan for co-op, multiplayer and the dedicated server |
| [LICENSE](LICENSE) | The Bus Manager licence |
| [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) | Licences of the code, fonts and data Bus Manager is built from |
| [TRADEMARKS.md](TRADEMARKS.md) | Use of the Bus Manager name and logos |
| [server/player-counter](server/player-counter) | The anonymous "players online" service for the website |

## Support and community

Bus Manager is free to play. If you enjoy it you can support development on [Ko-fi](https://ko-fi.com/adamikhlef).
Talk to us, report bugs and share ideas on [Discord](https://discord.gg/Ppx7u4g2Wt). Issues and pull
requests are in English.

## Licence

Bus Manager is **source-available, not open source**. You may download, play and share links to the
official downloads, and you are welcome to contribute to this project (issues, ideas, pull requests).
You may not publish your own version of the game. What you make in the game (liveries, lines,
timetables, depots, saves) is yours. Versions up to 0.4.25 were published under the AGPL-3.0 and
stay under it for the copies people received then. Read the full [LICENSE](LICENSE); other people's
code is listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Map data © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright). Bus Manager is an
independent game; it uses no assets, names or logos from other games.
