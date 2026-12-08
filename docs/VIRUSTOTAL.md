# VirusTotal scan of releases

Every release is scanned with [VirusTotal](https://www.virustotal.com) and the result is written into
the release text, so people can see for themselves that the downloads are clean.

## What happens

1. You push a version tag (`v0.4.26`). The **Build** workflow builds every system and attaches the
   files and `SHA256SUMS.txt` to the release.
2. The **VirusTotal scan** job (`.github/workflows/virustotal.yml`) downloads the release files,
   looks each one up by SHA-256 and uploads those VirusTotal does not know yet. It waits for the
   scan to finish.
3. It adds a table to the release text between `<!-- virustotal:begin -->` and
   `<!-- virustotal:end -->`: one row per file with the number of engines that flagged it, the
   names of those engines and a link to the full report. If the release text is empty, it is filled
   from the matching section of `CHANGELOG.md` first.
4. The **Discord announcement** runs afterwards. A failed or skipped scan does not block it.

Running the job again replaces the old table, it never adds a second one.

## Set up (once)

1. Make a free account at virustotal.com and copy your API key (profile, "API key").
2. In the GitHub repository: Settings, Secrets and variables, Actions, New repository secret,
   name `VT_API_KEY`, value the key.

Without the secret the job prints a notice and does nothing.

## Run it by hand

Actions, "VirusTotal scan", Run workflow, enter the tag (for example `v0.4.26`).

On your own computer (needs `gh` signed in):
`VT_API_KEY=... python3 .github/scripts/virustotal_release.py v0.4.26 YOZTeam/BusManager --dry-run`
scans and prints the table without touching the release.

## Good to know

- The free API allows 4 requests a minute and 500 a day. A release of about a dozen files takes
  15 to 30 minutes; the script pauses between requests on purpose.
- Unsigned programs are sometimes flagged by one or two lesser-known engines ("false positives").
  The table lists which engines flagged a file. Code signing (see `SIGNING.md`) lowers this.
- VirusTotal shares uploaded files with security companies. Release files are public anyway.
