# Changelog

All notable changes to Bus Manager. Newest first. The plan for what comes next is in
[ROADMAP.md](ROADMAP.md).

Versions are numbered by the release workflow; entries that are not released yet are listed under
**Unreleased**.

## Unreleased

### Added
- Escape opens the pause menu and closes it again. It does not interfere with Escape inside the
  planner, stop card, paint studio, depot tools or while typing.
- Bus plate overlays in the depot show only for the selected bus, or for every bus while the
  Buses menu is open.
- Rooms in the depot get a clear alley around them, a dark base and slightly different wall tints,
  so two rooms of the same kind next to each other stay two buildings.

### Changed
- Bus icons on the full map are bigger when zoomed out (about 36 x 15 pixels).
- Buses of one line never leave the first stop bunched together: when one left a moment ago the
  next waits at least half the timetable interval, whatever its own departure time says.

### Fixed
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
