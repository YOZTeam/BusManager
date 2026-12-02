# Signing the downloads

Signed files tell Windows, macOS and your players that a download really comes from the Bus Manager
team and was not changed on the way. The build workflow (`.github/workflows/build-reusable.yml`)
already contains every signing step. They stay **switched off until you add the secrets below**, so
the builds keep working unsigned until then.

Only builds from this repository (pushes to `main` and version tags) can use the secrets. Pull request
builds never see them.

## What is signed

| System  | What                                                            | Needs                                   |
|---------|-----------------------------------------------------------------|-----------------------------------------|
| Windows | `busmanager.exe`, `busmanager-installer.exe`, the Setup `.exe`  | a code signing certificate (.pfx)       |
| macOS   | the `busmanager` binary, the installer and `BusManager.app` (also notarized and stapled) | an Apple Developer account (99 USD / year) |
| All     | `SHA256SUMS.txt` attached to each release, plus `SHA256SUMS.txt.asc` (GPG) | a GPG key (free)                        |

Linux has no system-wide code signing; the GPG signature of `SHA256SUMS.txt` is how Linux players can
check their download.

## Secrets to add (Settings > Secrets and variables > Actions)

**Windows**
- `WINDOWS_CERT_PFX_BASE64`: your certificate as one line of base64 (`base64 -w0 cert.pfx`, or
  `[Convert]::ToBase64String([IO.File]::ReadAllBytes("cert.pfx"))` in PowerShell)
- `WINDOWS_CERT_PASSWORD`: the password of the .pfx

**macOS**
- `MACOS_CERT_P12_BASE64`: your "Developer ID Application" certificate exported from Keychain Access as
  .p12, as base64 (`base64 -i cert.p12`)
- `MACOS_CERT_PASSWORD`: the password you chose when exporting
- `MACOS_SIGN_IDENTITY`: the certificate name, like `Developer ID Application: Your Name (TEAMID)`
- `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD`: for notarization (create an app-specific password
  at appleid.apple.com). Without these three the app is signed but not notarized.

**GPG (checksums)**
- `GPG_PRIVATE_KEY`: `gpg --armor --export-secret-keys YOUR_KEY_ID`
- `GPG_PASSPHRASE`: the key's passphrase
- Publish the public key (`gpg --armor --export YOUR_KEY_ID`) on the website so players can verify.

## Where to get a Windows certificate

- A normal code signing certificate from a certificate authority (OV or EV; EV removes the SmartScreen
  warning at once, OV builds reputation over time). Export it as .pfx and use the secrets above.
- Free options exist for open source (for example SignPath Foundation) and Azure Artifact Signing is
  cheap, but both sign through their own service instead of a .pfx file. If you pick one of them, the
  two "Sign ..." steps for Windows in the workflow are the only place to change.

## Checking a download

```
# Windows (PowerShell)
Get-AuthenticodeSignature .\BusManager-Setup-windows-x64.exe

# macOS
codesign --verify --deep --strict --verbose=2 BusManager.app
spctl --assess --type execute --verbose BusManager.app

# Linux / any system
gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt
sha256sum --check --ignore-missing SHA256SUMS.txt
```

The in-game updater already checks the SHA-256 that GitHub publishes for every release file before it
replaces the game.
