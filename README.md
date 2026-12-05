<p align="center"><img src="docs/logo.png" alt="Bus Manager" width="420"></p>

<p align="center">
  A bus company management game on <b>real OpenStreetMap data</b>, built with Rust and Bevy.
</p>

<p align="center">
  <a href="https://github.com/YOZTeam/BusManager/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/YOZTeam/BusManager?include_prereleases&sort=semver&color=2e7d32"></a>
  <a href="https://github.com/YOZTeam/BusManager/actions/workflows/build.yml"><img alt="Build" src="https://img.shields.io/github/actions/workflow/status/YOZTeam/BusManager/build.yml?label=build"></a>
  <a href="https://github.com/YOZTeam/BusManager/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/YOZTeam/BusManager/ci.yml?label=tests"></a>
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/github/license/YOZTeam/BusManager"></a>
  <a href="https://github.com/YOZTeam/BusManager/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/YOZTeam/BusManager/total?color=2e7d32"></a>
  <a href="https://discord.gg/Ppx7u4g2Wt"><img alt="Discord" src="https://img.shields.io/discord/1573640143842058240?logo=discord&logoColor=white&label=discord&color=5865F2"></a>
  <a href="https://ko-fi.com/adamikhlef"><img alt="Ko-fi" src="https://img.shields.io/badge/Ko--fi-support-FF5E5B?logo=ko-fi&logoColor=white"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-555">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2021-b7410e?logo=rust&logoColor=white">
  <img alt="Bevy" src="https://img.shields.io/badge/Bevy-0.16-232326">
  <a href="https://github.com/YOZTeam/BusManager/pulls"><img alt="PRs welcome" src="https://img.shields.io/badge/PRs-welcome-brightgreen"></a>
</p>

Real cities from OpenStreetMap (downloaded in game), OSM-style map with German **H** bus stops,
a 3D depot, timetables, drivers and shifts, real bus routes and player-made bus mods.
Targets Windows, macOS and Ubuntu.

> **Status:** early development. Expect missing features.

## For players: the installer

Download `BusManager-Setup-<os>-<arch>` from the latest GitHub Release and run it. Supported: Windows x64 and ARM64, macOS Apple silicon (`arm64`) and Intel (`x64`), Linux x64 and ARM64.
It can **install**, **update**, **repair** and **uninstall** the game, and creates a Start menu /
applications-menu shortcut.

On Windows this is a standard setup wizard (Inno Setup) with Start menu and desktop shortcuts and an entry in
"Apps & features". Your saves and downloaded maps are kept when you uninstall.

Uninstall (Linux / macOS installer) can optionally delete the cities you downloaded.

## For developers

```bash
cargo run --release -p busmanager        # the game
cargo run --release -p busmanager-installer   # the installer
```

The installer downloads from GitHub Releases. Set your repository when building it:

```bash
BUSMANAGER_REPO=YOZTeam/BusManager cargo build --release -p busmanager-installer
```

(The included GitHub Actions workflow does this automatically.)

See [CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md) and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md). Issues must be in English.

## Support

Bus Manager is free. If you enjoy it you can support development on [Ko-fi](https://ko-fi.com/adamikhlef).

### Publishing a release

1. Bump `version` in the root `Cargo.toml` (`[workspace.package]`).
2. `git tag v0.2.0 && git push --tags`
3. The workflow builds Windows (x64, ARM64), macOS (Apple silicon, Intel) and Linux (x64, ARM64) and attaches:
   `busmanager-<os>-<arch>.zip|tar.gz` (what the installer and the in-game updater download),
   `BusManager-Setup-<os>-<arch>` (Windows: Inno Setup wizard) and `BusManager-macos-<arch>-app.zip`
   (a ready `BusManager.app` with the icon).

### Workflows

| Workflow | When | What |
|---|---|---|
| CI | push, PR | tests on Linux x64/ARM64, Windows, macOS; formatting |
| PR checks | PR | project rules (English, filled description, no binaries), fmt, clippy, tests |
| PR test builds | PR | builds all six systems; download the artifacts from the run (7 days) |
| Close invalid PRs | PR opened | closes PRs from outside the team that are empty, not in English, off `main`, or touch `.github/` |
| Build | push to `main`, tags | all six systems; a `v*` tag publishes the release |
| Security | push, PR, weekly | `cargo audit`, dependency review (CodeQL runs from GitHub's default setup) |
| Issue language | issue | closes issues not written in English |

How to put the website online: see [WEBSITE.md](WEBSITE.md).

Installed copies show an **Update** button once a newer release exists.

### Linux build dependencies

```bash
sudo apt-get install -y libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev \
  libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev
```

## Playing

Start the game, type a city name, pick the result. The map downloads from OpenStreetMap
and is saved on your computer, so it loads offline next time (listed under "Downloaded cities").
Optional: `busmanager path/to/city.osm.pbf` loads a local extract.

| Input | Action |
|---|---|
| Right / middle mouse drag, WASD, arrows | Pan |
| Mouse wheel | Zoom |
| N or "New line" | Open the route planner (deeper green map, Route panel on the left) |
| Click a stop / click a road | Add the stop / add a waypoint that bends the route along roads |
| Search box (click it, type, Enter) | Find a stop by name and add it |
| Backspace or "Undo" | Remove the last stop or waypoint |
| Enter or "Finish" | Open the line (free; assigns up to 2 unassigned buses) |
| Real routes list in the planner | Adopt a real OpenStreetMap bus route (stops, name, interval) as a starting point |
| "Timetable" in the Lines panel | First/last departure, interval and bus count; shows today's departures |
| Esc | Cancel |
| "+ Bus" in the Lines panel | Add a bus to that line |
| Space, 1 / 2 / 3 | Pause, speed x1 / x2 / x3 (1 game hour = 6 real minutes at x1) |
| Tab or Map/Depot buttons | Switch between map and 3D depot |
| Staff button | Hire and fire drivers |

Buildings, parks and water are drawn from OpenStreetMap too (buildings show when zoomed in), and stops near more buildings get more passengers.

Hover a stop to see its name and waiting passengers. A red dot on a stop means people are piling up.

## The depot and your fleet

The Depot view shows your parked buses in 3D (16 bays). Click a bus to see its card and side panel
(Service / Sell); hover cards show fuel, condition and cleanliness. Buy buses in the bus menu,
then assign them to lines from the map ("+ Bus"). Buses wear out while running and return to the
depot when they need service. Selling returns 60% of the price. Depot camera: wheel zoom, right/middle drag, WASD.

## Timetables, shifts and staff

The game has a clock (1 real second = 3 game seconds; the day starts at 05:30). Each line has a timetable
(default 06:00–20:30 every 15 minutes, or the `interval` of the imported OSM route). A bus assigned to the
line leaves the depot shortly before each departure, drives to the first stop, waits for the departure
time, runs a loop and either serves the next departure or returns to the depot. Every trip needs a driver
whose shift covers the departure time: **Early** 05:00–13:00, **Late** 13:00–21:00, **Night** 21:00–05:00.
Drivers are paid daily at midnight whether they drive or not; better drivers cost more but use less fuel and
wear buses less. Hire from the candidate list in the Staff view (new candidates every morning). Trips
with no bus or no driver are shown as missed in the timetable panel. Passenger demand follows the time of
day (rush hours around 08:00 and 17:00, quiet nights).

## Real bus routes

The city download now includes OpenStreetMap `route=bus` relations. In the route planner they are listed
under "Real routes (OSM)" (search by number or name); picking one fills the stop list, which you can adjust
before pressing Finish. Cities downloaded with older versions keep working but have no real routes until
they are downloaded again (delete the city's cache file in the BusManager `cache` folder).

## New game, company and HUD

**New Game** first asks for your **company name** and **logo** (one of six built-in logos, or your own PNG/JPG
by typing its file path). They are saved and shown in the HUD; later they will be used for customer reviews,
social media and contracts. Then you pick the city. The HUD has the money/clock card (bottom left), coloured
buttons for Depot, Shop, Build, Staff, Lines and Menu. In the depot view a **minimap** sits bottom right; click it to
open the big map at that spot, and close the map with the red X (top right) to return to the depot. The map view
shows the Lines list and **Missions** that pay cash rewards.

## Game modes, saving and loading

New Game asks for your company, then a **game mode**: **Casual** (more money, cheaper drivers), **Realistic**
(limited money, full wages) or **Sandbox** (unlimited money, no wages). The **Menu** button in the game opens the
pause menu: Resume, Save game, or save and quit to the main menu. The game also autosaves every morning and when
you leave to the menu. **Continue** loads the newest save; **Load Game** lists them all (Load / Delete).
Saves are JSON files in `<user data dir>/BusManager/saves`. They store lines (stops and waypoints), timetables,
buses and their condition, drivers, money, missions and the clock. Buses that were on the road return to the
depot when a save is loaded.

## Updates

On every launch the game checks the GitHub Releases of this repository in the background. If a newer
version exists, a dialog shows the changelog (the release notes) with **Download** (opens the release page)
and **Remind me later**. Turn the check off in Options. It stays silent when offline or when the repository is private.

## Bus mods

Four categories: Minibus, Solo bus, Double-decker, Articulated (10 built-in buses; shop tabs per category). Add your own by dropping a folder into
`<user data dir>/BusManager/mods/buses/<name>/` (or `mods/buses/` next to the executable) containing
`model.glb` and `bus.json`. See `mods_example/buses/double-decker`. Model convention: origin on the ground
below the bus center, length along Z, front toward +Z, 1 unit = 1 meter. `bus.json` fields: `name`,
`capacity`, `price`, optional `category` (`minibus`/`solo`/`doubledecker`/`articulated`, guessed from size if missing), `length`, `width`, `height`, `rotation_y`, `scale`.

## Depot, stands and rooms

A new company starts with **no stands and no buses**. Use the toolbar at the bottom left:

- **Build** (hammer): pick an item and click **anywhere** on your lot (grid with a preview): parking stands, and rooms: fuel station, workshop and wash bay (**required** to refuel, repair and wash buses; build as many as you like) plus a break room. Demolish refunds half. Expand the lot (3 levels). Rooms have a daily upkeep.
- **Buses**: the bus menu (Owned / New / Second-hand, with a thumbnail of each bus). It only opens from this button. Every bus needs its own stand.
- Main menu: **Update map** next to a downloaded city re-downloads the latest OpenStreetMap data.

## Roadmap

### Done

**Core game**
- [x] 3D depot with day/night cycle, fleet, bus mods; route-planning screen (waypoints, stop search, live length/time)
- [x] Timetables, shifts, staff, real OSM bus routes as a starting point
- [x] Depot v2: free placement of stands and rooms (fuel station, workshop, wash bay, break room), several of each, no starting staff / stands / buses
- [x] Bus menu (owned / new / second-hand, thumbnails, buy up to 10 with one paint and pattern)
- [x] Passenger destinations; stops have demand only while a line with a running shift serves them
- [x] Save/load, game modes (Casual / Realistic / Sandbox), company name and logo, choose your depot location
- [x] Game pace: 1 game hour = 6 real minutes, speeds x1 / x2 / x3

**Growth**
- [x] Research menu (categories, picture cards, scrolling): lot expansion, efficient engines, driver training, city marketing; instant in Sandbox
- [x] Map tiles: four directional researches (up to 99 each) open 10 km tiles around your starting city, downloaded in-game with a progress bar
- [x] External depots (research): extra indoor depots, up to 100 stands each, nameable, own buses
- [x] Own bus stations (B) with upkeep, and demolishing them (X)
- [x] Update data button for every save (starting city and all tiles)

**Look and feel**
- [x] Map look (building colours, shadows, night tint), 3D bus pictures in the real paint, smooth turning
- [x] UI polish (panel shadows, hover fades, rolling money counter), hover tooltips, Graphics API option

**Distribution**
- [x] Update checker with changelog, in-game updater (SHA-256 checked), Discord Rich Presence
- [x] Website on GitHub Pages (publishing steps in WEBSITE.md), Windows Inno Setup installer, macOS app icon and `.app` zip
- [x] CI: fmt/clippy/tests on three systems, security workflow (cargo audit, CodeQL, dependency review)

### Still to do

- [x] Real demand from building types and points of interest (hospitals, schools, malls, flats weigh more than sheds; applies to new stations too). Cities downloaded before this update get POI nodes after "Update data"
- [x] Stop upgrades (Upgrade tool, U): shelter, benches and lighting, live info display. More riders, bigger platforms, monthly upkeep
- [x] Stop card (click a stop: level, waiting riders per line, upgrade, demolish), stations list icon on the big map, Depots button in the bottom bar, stations built while drawing a line (B)
- [x] Passenger badge polish: colour shows how full the platform is (yellow, orange, red)
- [x] Finance menu (click the money balance): profit graphs per hour/day and per line, bank loans, ticket price per line (prices change how many people ride)
- [x] Bus upgrades (select a bus in the depot): engine tune, reinforced parts, comfort seats + A/C
- [x] Casual / Realistic / Sandbox differences: costs, wear, riders, loan terms, random events in Realistic
- [x] Customer reviews and reputation (click the company name): stars move the riders
- [x] Social media feed (company panel, "Social feed" tab): citizens post about service and events, the company posts fleet milestones, partners and updates; followers bring up to +4% riders
- [x] Contracts use the company name and logo, and are signed with a signature: the company name in a handwriting font (Dancing Script, OFL) or a signature the player draws in the studio
- [x] Tiles: research any tile touching the opened area (the grid fills in between the four directions); click a tile on the map for a preview (position, coordinates, cost, time) before researching
- [x] External depots: "Look inside" 3D hall (one stall per stand, parked buses, staff of that depot); crew is hired per depot (depot chips in the Staff menu, "Move to" button); crews at external depots work with portable equipment at 60% speed, the main crew lends a hand at 30%
- [x] Missions panel state (open or tucked away) is saved with the game
- [x] Refund when demolishing an own station: half of the build price plus half of the stop upgrades bought (shown on the Demolish button)
- [x] Keybinds settings (Options > Keybinds): rebind pause, speeds, depot/map, new line, station, finish, cancel, undo and the view movement keys; a key already in use is swapped; saved in the settings file; "Reset to defaults"
- [x] Livelier 3D depot surroundings: many more buildings, parks and trees out to the zoom limit, cars that queue and stop at working traffic lights, a fence around the depot lot with an opening at every bus exit lane (and the driveway), and a zoom-out limit (depot view and map) so the end of the map never shows
- [x] Real-computer check tooling: graphics report (card, driver, API, frame stats) in Options, per-day balance log (`balance-log.csv`), checklist in `docs/GPU-CHECKS.md` — the checks and balance tuning themselves still need real machines and play sessions
- [x] Signed installers: Windows code signing and macOS notarisation in CI when the secrets exist, SHA256SUMS + optional GPG signature (`docs/SIGNING.md`) — needs your certificates to take effect
- [x] Bus paint: body, pattern (5), pattern colour and skirt colour, shown in 3D, thumbnails and on the map; repaint owned buses for $350
- [x] Bus paint v2: Paint studio (pixel editor with pencil, line, box, circle, fill, eraser, undo; PNG/JPG import) makes liveries printed on both sides of the bus (3D, thumbnails); up to 24 saved in the config folder; chosen in the "Your order" block
- [x] Ticket inspector contracts are with a security company that supplies 9 inspectors; inspectors work in groups of 3-5 and the whole group checks one bus
- [x] Timetable menu unlocked by a research (Operations: Timetables)
- [x] Bus stops: "Upgrade all stops on lines" button in the station list, rename a stop from its card (saved)
- [x] Line editor ("Stops" button on each line): scheduled time per stop (early or late is fine, the bus never waits except at a terminus), terminus stops (everybody leaves, driver waits for the stop's time, max 2 per stop), on-time percentage per line
- [x] Bus menu restyled like the staff screen: big panel with tabs (Your buses / New buses / Second-hand), 4 big cards per page with picture, condition/economy bars and Buy/Select buttons, and a "Your order" block (quantity, paint, equipment)
- [x] All staff roles: Mechanics, Researchers, Cleaners and Service staff can be hired (own tabs) and work in the depot during their hours (repair / research faster / wash / refuel); new "Work hours" tab sets each role's hours (drivers work only on shifts)
- [x] Staff visible in the 3D depot (drivers walk to their buses, mechanics/cleaners/service staff work at buses, researchers sit at desks) and a new Changing room building (staff walk out of it; crew works 10% faster); staff are now full 3D people (head with face and hair, torso, arms with hands, two-part legs with shoes) that swing arms and legs while walking and sit with bent legs at desks
- [x] 3D indoor views: click a room of your depot to look inside (roof off, furniture, resting/waiting staff), "Leave building" or click elsewhere to go back
- [x] Open depot: no curbs or fences; only the land you own is asphalt, the rest stays green with survey marks until a Lot expansion research turns it into depot area
- [x] Multi-language: English, Arabic (right-to-left text, Noto Sans Arabic font) and French; choose it in Options. Translations are plain text files (`game/lang/*.txt`); players can add or fix a language with `<config>/BusManager/languages/<code>.txt`
- [ ] Discord invite to play (on hold, not required for now; would come with a co-op mode)
- [x] Players counter on the website: Node.js service in `server/player-counter`, anonymous heartbeat from the game (Options: "Share that I am playing"), badge on the website
- [ ] (on hold, not required for now) More languages and a mirrored (right-to-left) layout for Arabic; today Arabic text is shaped and read right to left but panels keep their left-to-right layout
- [x] Bus equipment upgrades (IBIS, ticket and card validator, announcements, info display, USB, Wi-Fi...); new buses come with them unless unchecked
- [x] Bus maintenance (tires, wipers, battery, engine, lights, equipment)
- [x] Ticket inspectors (appear in buses on the map)
- [x] Bigger 3D depot (4x lot, 26x20 cells): buses leave along roads to the edge of the scene and come back in, reversing into their bay; buses wait behind each other. Existing stands keep their place (lot expansion now 18 / 22 / 26 columns)
- [x] Working destination displays on 3D depot buses (LED dot-matrix: line number + last stop, "NO SERVICE" when unassigned)
- [x] Timetable menu (calendar button in the bottom bar): shifts per depot, shifts and a fixed driver per bus, bus group per line (default All); dispatch follows it
- [x] Security: zip 9.x (fixes all 9 Dependabot alerts), workflow permissions, six-platform builds, PR workflows
- [x] Tile and city downloads try five Overpass servers, three rounds with pauses, and the error lists what every server answered
- [x] Contracts (Finance menu): suppliers for fuel, electricity, parts, Wi-Fi, ticket inspectors; advertisers come to us; negotiation via the researchers ($300, 2 days)
