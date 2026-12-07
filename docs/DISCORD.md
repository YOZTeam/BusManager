# Announcing releases on Discord

When a version tag (`v0.5.0`) is published, the **Build** workflow ends with an **Announce release**
job. It posts one detailed embed to a Discord channel:

- the title "Bus Manager v0.5.0 is out!" linking to the release, with the game icon and a screenshot
- a summary ("15 changes (10 new, 3 changed, 2 fixed)")
- the changes, taken from the matching `## 0.5.0` section of [CHANGELOG.md](../CHANGELOG.md)
  (or from `## Unreleased` when that section does not exist yet), split into New / Changed / Fixed
- download links per system (Windows, macOS, Linux; x64 and ARM64) taken from the files attached to the release
- a note about `SHA256SUMS.txt`, and links to the full changelog, the website and Ko-fi

Nobody is pinged by the post (`allowed_mentions` is empty). Long change lists are shortened to fit
Discord's limits and end with "… and N more in the changelog".

## One-time setup

1. In Discord open the channel for announcements: **Edit Channel -> Integrations -> Webhooks -> New Webhook**.
   Name it, copy the **Webhook URL**.
2. In the GitHub repository: **Settings -> Secrets and variables -> Actions -> New repository secret**.
   Name: `DISCORD_WEBHOOK_URL`, value: the URL. Keep it secret: anybody with it can post in that channel.

Without the secret the job does nothing and does not fail the release.

## Tips

- Write the release notes first: move the **Unreleased** entries of `CHANGELOG.md` under a new
  `## <version>` heading before you tag. That is what Discord shows.
- Post a release again (or a missed one): **Actions -> Announce release -> Run workflow**, enter the tag.
- Try it without sending anything:

  ```bash
  python3 .github/scripts/discord_release.py v0.5.0 YOZTeam/BusManager --dry-run
  ```

  (needs the GitHub CLI `gh`; without it the embed links to the release page.)
- The script and its tests are in `.github/scripts/`; CI runs the tests on every push.
