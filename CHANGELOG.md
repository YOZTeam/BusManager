# Changelog

All notable changes to Bus Manager. Newest first. The plan for what comes next is in
[ROADMAP.md](ROADMAP.md).

Versions are numbered by the release workflow; entries that are not released yet are listed under
**Unreleased**.

## 0.4.27

- Fixed: saves now read decimal numbers back exactly on every system (a Windows-only test failure; matters for co-op too). Security: serde_json 1.0.157 or newer is required (RUSTSEC-2026-0649/0650); advisories that cannot be acted on yet are listed with reasons in `.cargo/audit.toml`; test passwords are no longer written in the test code.

### Added
- Under the hood (co-op prep): saving and loading a game moved into the window-less `busmanager-sim` crate, shared by the game and the server. Save files are unchanged.
- Dedicated server (`busmanager-server`, lobby stage): players join with name and optional password, chat, share one clock, first player is the Owner (kick, lock selling). Releases now include server files for every system, a Docker image (GitHub container registry) and a Pterodactyl egg. With `--map` the server also runs the real simulation (same rules and time systems as the game, no window) so several players share one company; it saves and continues from a save file, and sends every joining player the whole game. See `docs/SERVER.md`.
- **Play online (first version)**: main menu > Play online. Join a server by address, name and password, or **Host my latest save** (the game serves it on port 26500 and you join your own game). Everyone runs the same company; every command goes through the server. In the game: **Enter** opens a chat line (Enter sends, Escape closes; hotkeys pause while you type) and a corner box lists the players (Owner marked). Not yet: smaller updates between full snapshots (every 10 s the game compares its buses, lines, buildings, research and staff with the server's; if they differ twice in a row it rebuilds itself from the server's world behind the loading screen, and money always follows the server). Your map data must match the server's (the game tells you to update the map if not).
- Under the hood (co-op prep): the systems that advance the game (dispatching, bus movement, boarding and paying, contracts, reviews, social feed, research, crew work, inspectors, conditions) moved into the window-less `busmanager-sim` crate. Bus sprites and inspector badges are now attached by the game after the simulation spawns them. No change to how the game plays.
- Update channels: Options > **Update channel** switches between **Stable** (finished releases) and
  **Beta** (pre-releases such as `0.5.0-beta.1` too). Versions with a dash are published as GitHub
  pre-releases and marked Beta in the Discord post; `0.5.0` counts as newer than its betas. Changing
  the channel checks again at once.
- The update window shows a download progress bar with the megabytes loaded and a percentage.
- Linux installers are now `BusManager-Setup-linux-<arch>.run` and the macOS installers
  `BusManager-Setup-macos-<arch>.app.zip` (an app you open with a double click), so every download
  has a file extension. The program inside the plain `busmanager-<system>.tar.gz` keeps its name
  because older versions' updaters look for it.
- Secrets scan: a new workflow checks every push, pull request and week for passwords, tokens and
  keys with gitleaks; see `docs/SECRETS.md`.
- Loading screen with a progress bar and tips when you load a game, start a new one or expand the map.
- **Options** in the pause menu: change graphics, language, keys and update settings without leaving
  the game.
- Crash reporter: if the game crashes, a window shows what will be sent (version, system, graphics card,
  settings, error and backtrace; your home folder name is removed), lets you add a comment and choose
  **Send and close**, **Send and restart** or **Close without sending**. Reports are also kept in
  `<data folder>/BusManager/crashes/`. The counter server got a `/crash` endpoint (see
  `server/player-counter/README.md`). Dev option: `BUSMANAGER_TEST_CRASH=1` crashes on purpose.
- Co-op groundwork: new `proto` crate (messages, limits, binary framing) and a command layer in the game;
  pause, speed, everything about buses (buy, sell, service, paint, equipment, parts orders) and everything
  about lines and timetables (new line, buses, times, stop rules, shifts, drivers, groups, fares) and staff (hire, fire, move, work
  hours, inspectors) and depot and map (building, lot, external depots, own stations, stop upgrades, names) and money and research (loans, contracts, researches, map tiles) and company (social posts, drawn signature) already go through it. No visible change.
- New `sim` crate (`busmanager-sim`): the game's data and the rules behind all commands now live in a crate
  without windows or graphics, ready for a dedicated server. The game behaves the same.
- Plan for co-op and multiplayer with a dedicated server and a Pterodactyl egg: `docs/MULTIPLAYER.md`.

### Changed
- Windows: the black console window no longer opens with the game. Start the game with `-debug` to get it
  back; it then also logs the network traffic (every request sent and answer received).
- Release builds keep function names in the program (`strip = "debuginfo"`) so crash reports are readable.

## 0.4.26

### Added
- Issue triage: new issues get an `area: ...` label from the "What is it about?" answer and a milestone
  by kind and topic (created when missing); regressions and crashes go to "Bugs and crashes"; crash
  reports with a Rust panic are labelled `crash` and linked to earlier reports of the same panic.
- Licence: Bus Manager now has a written licence (`LICENSE`). The game is free to play and the source
  is public for reading and contributing to the official project; publishing your own version is not
  allowed. What you make in the game stays yours. Versions up to 0.4.25 stay under the AGPL-3.0 for
  the copies people received. `THIRD_PARTY_NOTICES.md` lists the licences of all Rust crates, fonts
  and the map data; the Credits screen, README, website footer, FAQ and `TRADEMARKS.md` say so.
- VirusTotal scan: after a release is published, every file is scanned with VirusTotal and a table
  (result per file, flagging engines, link to the full report) is added to the release text. Set the
  `VT_API_KEY` secret; see `docs/VIRUSTOTAL.md`. It can also be run by hand.
- Discord announcement: when a version tag is published, a detailed embed (changes from this
  changelog, download links per system, checksums) is posted to Discord by webhook. Set the
  `DISCORD_WEBHOOK_URL` secret; see `docs/DISCORD.md`. The workflow can also be run by hand.
- The README is rewritten (features, download table, install, quick start, troubleshooting, file
  locations, mods, building, releasing, documentation table).
- The website has new pages: Guide, Changelog, Roadmap (both built from the Markdown files by
  `tools/build_site.py`), FAQ and Bus mods, and an updated home page with the new features.
- Parts storage: a new building (6,000, 20 a day) that holds spare parts for the mechanics. Click
  it to see the shelves and order parts: an order costs 60% of the shop price and a delivery van
  (white, blue stripe) drives in from the street, stops at the storage, unloads crates and leaves
  about 20 game minutes later. Buses give way to the van. One storage holds 40 parts.
- Mechanics now fit parts from the storage (one unit renews one part fully); without stock they
  only repair the body. Renewing a part by hand from the stock costs only 25% of the shop price.
  Stock and open orders are saved.
- Graphics quality in Options: Low, Medium, High (default) and Ultra, applied at once. It sets
  shadows (off / map size / cascades / soft edges), anti-aliasing, how much of the city's
  buildings, trees and cars is shown (half, three quarters, all), and on Ultra shadows from far
  buildings too. Hidden cars leave the traffic.
- Escape opens the pause menu and closes it again. It does not interfere with Escape inside the
  planner, stop card, paint studio, depot tools or while typing.
- Bus plate overlays in the depot show only for the selected bus, or for every bus while the
  Buses menu is open.
- Rooms in the depot get a clear alley around them, a dark base and slightly different wall tints,
  so two rooms of the same kind next to each other stay two buildings.

- New and second-hand buses now drive into the depot from the road one after another and reverse
  into their bay, instead of appearing. Their plate overlay shows once they have parked.
- Researching a map tile now looks for the city or town in that direction and downloads it the
  same way the new-company download does, then merges it. Where there is no city (countryside) the
  tile area is downloaded as before. The progress bar shows "building roads and buildings" while
  the data is turned into the map.
- The sea is drawn next to coast lines, and well known places (hospitals, universities, stations,
  airports, stadiums, museums, monuments, castles, attractions) have icons on the full map.
  Cities downloaded earlier get them after "Update data".
- Staff find their way: they walk around rooms and parked buses, go into rooms and come out
  through the door, keep apart from each other, and step aside for or wait for buses that drive.

### Changed
- Buses in the depot yard follow traffic rules: a lane is used in one direction at a time, a bus
  gives way to the one already on the lane or closer to the exit, and buses keep their distance.
  A bus that had to wait finishes its way out later instead of vanishing early.
- Bus icons on the full map are bigger when zoomed out (about 36 x 15 pixels).
- Buses of one line never leave the first stop bunched together: when one left a moment ago the
  next waits at least half the timetable interval, whatever its own departure time says.

### Fixed
- Release checksums: the checksum job failed on a folder in the Linux/macOS artifacts (`sha256sum: pack:
  Is a directory`); the folder is no longer uploaded and only files are summed.
- Discord announcement: when Discord answers 400 to the embed (it does not say why), the post is
  tried again with less decoration (no pictures, then no footer) and finally as a plain message.
- Security: `serde_json` updated to 1.0.157 (three advisories, RUSTSEC-2026-0649, -0650 and -0659).
- Map downloads no longer accept half-finished answers. When a map server runs out of time it
  still replies "OK" with only part of the data; that is now detected, the next server is tried,
  and a half-finished file in the cache is deleted and downloaded again. This was the cause of
  new areas with missing roads and buildings after restarting.
- Returning to the main menu with "Save and quit to main menu" showed only the depot scene without
  the menu; the menu is now rebuilt every time it opens.

## 0.4.25

### Added
- A lively 3D depot surrounding: many more buildings, small parks and trees out to the zoom
  limit, cars that follow routes, keep their distance and stop at working traffic lights.
- A fence around the depot lot with an opening at every bus exit lane and at the driveway.
- Graphics report in Options (card, driver, graphics API, frame statistics) saved as
  `gpu-report.txt`, and a per-day balance log `balance-log.csv` (see `docs/GPU-CHECKS.md`).
- Signed installers in CI (Windows code signing, macOS notarisation, SHA256SUMS and an optional
  GPG signature), see `docs/SIGNING.md`.

### Changed
- Zooming out is limited in the depot view and on the map so the end of the map never shows.

## 0.4.24 and earlier

Summarised in the "Done" part of [ROADMAP.md](ROADMAP.md): paint studio and liveries, contracts
with signatures, external depots with a 3D hall and per-depot crews, 3D human staff, demolish
refund, keybinds, missions panel, and everything before.
