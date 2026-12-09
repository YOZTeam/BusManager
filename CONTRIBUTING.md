# Contributing

Thanks for helping! A few ground rules keep the project healthy.

## Language

Issues, pull requests, commit messages and code comments are in **English**.

## Before you start

- Check [ROADMAP.md](ROADMAP.md) and the open issues.
- For anything bigger than a small fix, open an issue first so we can agree on the approach.

## Building

```bash
cargo run -p busmanager --release     # the game
cargo test --workspace                # unit tests
cargo fmt --all                       # formatting (CI checks it)
```

Linux needs a few system libraries, see the README. The first build of Bevy takes a while.

Handy test options: `BUSMANAGER_CLOCK=05:50` starts the game clock at that time, `BUSMANAGER_WEAR=120` makes buses wear out quickly.

## Issues are sorted automatically

Pick the closest topic in "What is it about?" when you open an issue. The *Issue triage* workflow turns it
into an `area: ...` label and puts the issue in a milestone (bugs, regressions and crashes in "Bugs and
crashes"; requests by topic in Gameplay, World and graphics, Interface and languages, or Installer and
mods). A report with a Rust panic gets the `crash` label and a link to an earlier report of the same
panic. Maintainers can change any label or milestone; it is never set again once it has one.

## Licence of contributions

Bus Manager is under the [Bus Manager licence](LICENSE). Contributing is welcome and encouraged, forking
to publish your own version is not. By opening a pull request you confirm that you wrote your change (or
may share it) and agree that it is published as part of Bus Manager under that licence. You keep the
copyright of what you wrote.

## Art, fonts and sounds

Only submit assets you made yourself or that have a license allowing redistribution (state the license in the PR).
**Never include assets, logos, names or screenshots taken from other games.** This project is inspired by
bus-management games but must stay legally independent.

## Bus mods

Community bus models are welcome (see "Bus mods" in the README). Only glTF/GLB models and a `bus.json` are accepted, never executable code.

## Pull requests

- One topic per PR, small and focused
- Fill in the PR template, add screenshots for visible changes
- Keep the code simple; match the style of the surrounding code

## Website

The website is the `docs/` folder. After editing `CHANGELOG.md`, `ROADMAP.md` or `tools/site/*.html`, run `python3 tools/build_site.py` and commit the generated pages (see WEBSITE.md).
