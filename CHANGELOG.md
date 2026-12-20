# Changelog

## Anvil 1.4.0 — Unreleased

- Introduced `anvil-platform` 0.1.0, a shared Rust crate for desktop integrations with no GUI dependencies.
- Moved Windows sign-in startup registration into the crate. Anvil keeps its existing `Anvil` registry value, quoted executable path, `--tray` flag and Task Manager override handling.
- Moved foreground-window detection into the crate. Anvil still decides when to send notifications and excludes the console and hidden tray windows from foreground detection.
- Added shared Linux and macOS stubs. Queries report unavailable functionality separately from a negative result, and startup changes return an error without modifying system settings.
