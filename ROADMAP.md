# Roadmap

What is done, what is being worked on, and what is planned for Bus Manager. Shipped changes are
described version by version in [CHANGELOG.md](CHANGELOG.md).

## Planned (in this order)

**Fleet and 3D realism**
- [x] New and second-hand buses drive in from the road one after another (4 s apart), enter the depot and reverse into their bay
- [x] Better bus collisions in the yard: lanes are used in one direction at a time, buses give way to the one already on the lane or closer to the exit, and keep their distance (a simulation test checks that nobody overlaps or gets stuck)
- [x] Paths and collisions for the 3D staff: path finding around rooms and parked buses, rooms entered and left through their doors, people keep apart, step aside for and wait for buses that drive

**Map and city**
- [x] Tile research downloads the city in that direction like the new-company download does, with a real progress bar, retries and a complete result (roads, buildings, stops)
- [x] Oceans and large water on the full map
- [x] Icons of important buildings and monuments on the full map

**Graphics**
- [x] Quality options: Low, Medium, High, Ultra (shadows, render scale, anti-aliasing, draw distance, scenery and traffic density, extra effects)

**Workshop**
- [x] Workshop storage building holding parts for the mechanics
- [x] Order parts: a delivery van drives into the depot, unloads at the storage and leaves

**Release and presentation**
- [x] README in the style of a polished project page
- [x] Website and documentation (`docs/`) fully updated
- [x] Detailed Discord embed sent by webhook when a release is published
- [x] Licence (`LICENSE`, `THIRD_PARTY_NOTICES.md`)
- [x] VirusTotal scan of release files, log added to the release text
- [x] Stable / Beta update channels (pre-releases) in Options
- [x] Download progress bar in the update window
- [x] File extensions for the Linux (`.run`) and macOS (`.app.zip`) installers
- [x] Secrets scan workflow (gitleaks)
- [x] Loading screen when a game is loaded or created
- [x] Options reachable in-game (pause menu)
- [x] Crash reporter window: send and close / send and restart / close without sending
- [x] Co-op and multiplayer plan ([docs/MULTIPLAYER.md](docs/MULTIPLAYER.md))

**Planned**
- [ ] Phase 0: command layer (started: protocol crate, pause/speed, fleet, lines and timetables, staff, depot and map, money and research, company done: all six command groups) and simulation crate (stages 1 and 2 done: data, command rules and the systems that advance time live in `busmanager-sim`; dedicated server runs the simulation headless (lobby, Docker, egg done); saves and the world snapshot done; smaller updates, the game client and encryption are next)
- [x] Phase 1: headless server (lobby, simulation, saves, snapshots)
- [~] Phase 2: co-op for 2-8 players: Play online screen (join / host my save) done; chat + player list done; voice chat idea, in-place resync done; deltas, encryption still to do
- [ ] Phase 3: Docker image and Pterodactyl egg
- [ ] Phase 4: multiplayer with several companies

**On hold (not required for now)**
- [ ] More languages and a mirrored (right-to-left) layout for Arabic
- [ ] Discord invite to play, together with a co-op mode (see [docs/MULTIPLAYER.md](docs/MULTIPLAYER.md))

## Done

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

### Details of what was added over time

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
- [x] Players counter on the website: Node.js service in `server/player-counter`, anonymous heartbeat from the game (Options: "Share that I am playing"), badge on the website
- [x] Bus equipment upgrades (IBIS, ticket and card validator, announcements, info display, USB, Wi-Fi...); new buses come with them unless unchecked
- [x] Bus maintenance (tires, wipers, battery, engine, lights, equipment)
- [x] Ticket inspectors (appear in buses on the map)
- [x] Bigger 3D depot (4x lot, 26x20 cells): buses leave along roads to the edge of the scene and come back in, reversing into their bay; buses wait behind each other. Existing stands keep their place (lot expansion now 18 / 22 / 26 columns)
- [x] Working destination displays on 3D depot buses (LED dot-matrix: line number + last stop, "NO SERVICE" when unassigned)
- [x] Timetable menu (calendar button in the bottom bar): shifts per depot, shifts and a fixed driver per bus, bus group per line (default All); dispatch follows it
- [x] Security: zip 9.x (fixes all 9 Dependabot alerts), workflow permissions, six-platform builds, PR workflows
- [x] Tile and city downloads try five Overpass servers, three rounds with pauses, and the error lists what every server answered
- [x] Contracts (Finance menu): suppliers for fuel, electricity, parts, Wi-Fi, ticket inspectors; advertisers come to us; negotiation via the researchers ($300, 2 days)
