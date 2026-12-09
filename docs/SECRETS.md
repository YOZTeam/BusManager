# Secrets scan

A **secret** is anything that gives access to an account or a service: passwords, API keys, tokens,
webhook addresses, private keys, signing certificates. They must never be committed to this
repository, even once: Git remembers them forever and the repository is public.

## What is checked

The **Secrets scan** workflow (`.github/workflows/secrets-scan.yml`) runs
[gitleaks](https://github.com/gitleaks/gitleaks) on

- every push to `main` (the whole history and the current files),
- every pull request (the commits of the pull request and the files),
- every Monday, and by hand ("Run workflow").

It fails when it finds something that looks like a secret; the log shows the file, the line and the
rule (the secret itself is hidden with `--redact`). The program is downloaded from the gitleaks
release and its checksum is verified, so no account or licence key is needed.

GitHub's own **secret scanning with push protection** (Settings, Advanced Security) is worth turning
on as well: it blocks a push that contains a known kind of token before it reaches the repository.

## Where the real secrets live

In the repository settings, Secrets and variables, Actions: `DISCORD_WEBHOOK_URL`, `VT_API_KEY`, the
signing secrets from [SIGNING.md](SIGNING.md). Workflows read them as `${{ secrets.NAME }}`.

## If the scan finds something

1. **Treat the secret as stolen.** Revoke it or make a new one at the service (a Discord webhook:
   delete it and create another; a token: revoke it). Removing the line from the code is not enough.
2. Put the new secret in the Actions secrets, not in a file.
3. Remove the old one from the files. Rewriting history is optional once the secret is revoked.
4. A false alarm (a fake key in an example, a long random-looking string that is not a secret): add
   the file to `paths` or the text to `regexes` in the `[allowlist]` of `.gitleaks.toml` with a short
   comment, or add its fingerprint (printed in the log) to a `.gitleaksignore` file.

## Locally

With gitleaks installed: `gitleaks git --config .gitleaks.toml --redact -v .` (history) and
`gitleaks dir --config .gitleaks.toml --redact -v .` (files).
