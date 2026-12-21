# Changelog

## GPUI Kit 0.2.0 — 2026-12-21

- Published the first independent GPUI kit line, `gpui-kit-v0.2.0`, for
  Windows desktop applications. The kit pins GPUI and gpui_platform 0.3.0
  and re-exports their APIs through `anvil-gpui`.
- Included window bootstrap, system theme and language selection, typography,
  palettes, controls, focus helpers, dialogs and the component gallery.
  Settings serialization and wallpaper support are opt-in features.
- Added a standalone Rust 1.100.1 starter with a compact release profile
  and documented an incremental migration from egui with profile rollback.
  Existing egui clients can keep their current kit tags.

## Anvil 2.1.0 — Unreleased

- Optimized both Windows executables for size. The GPUI and egui workspaces
  now use `opt-level = "z"`, fat LTO and one code generation unit for release
  builds. Full optimization across crates may increase build time.
- Reduced the locally built Windows x64 ZIP from 25.70 MiB in 2.0.0 to
  15.31 MiB in 2.1.0 (40.42%). The GPUI executable went from 37.73 to
  19.44 MiB and the egui fallback from 31.93 to 20.09 MiB.
- Kept panic unwinding, the existing reqwest update client and the shared
  settings format. The ZIP still contains `anvil.exe` and `anvil-egui.exe`.
- Documented how other applications can opt in at their own workspace root.
  Library versions, dependency selections and development profiles are unchanged.

## Anvil 2.0.0 — Unreleased

- Made the GPUI client the default Windows `anvil.exe`. Starting without
  arguments now opens the existing portable or roaming profile. `--tray`
  works with the default profile and keeps the window visible if tray setup
  fails. Explicit `--working`, read-only `--config` and both demo modes remain.
- Kept `anvil-egui.exe` in the same Windows x64 archive for manual rollback.
  Both clients share the profile lock, settings format and application icon.
  Exit the current client before switching to the other one.
- Enabled Windows sign-in startup controls for writable standard profiles.
  The startup command uses `--tray` and does not include a custom profile.
- Restored in-app installation of the standard Anvil update archive using
  SHA256SUMS. Confirm the version before downloading, follow progress, then
  restart explicitly. A failed restart leaves the existing window open.
- Added a local packaging script and a Cargo alias for the GPUI client.
  The release workflow builds both workspaces before signing and packaging.
  The fallback Cargo package is now named `anvil-egui`.
- Preserved Anvil's existing launcher key and history when scanning the root
  workspace. The project reports the application version even though the
  GPUI package lives in a separate workspace.

## Anvil 1.9.2 — Unreleased

- Restored commit history, working tree changes, CI, releases, installation,
  rules and notes alongside the existing dependency tab in the experimental
  GPUI Forge. Installation and dependencies are Rust-only. The selection
  follows each project. Switching projects during a read no longer leaves the
  view busy, and checking rules preserves the release wizard draft.
- Scoped uninstall confirmation to the project and binary. Read-only sessions
  cannot open notes or installation folders from these tabs.
- Added job cancellation and log shortcuts, command names and progress details.
  Failed submissions now leave the queue's pending state. Compiler locations
  open in VS Code after checking the file and project boundary.
- Added masked GitHub token entry and removal using Windows Credential Manager.
  Leaving the settings section discards pending input. Storage errors no longer
  propagate backend messages to the UI.
- Added Godot editor selection, source launch and background Windows export
  followed by play. Added Unity Hub version matching and project launch.
  Reject unsafe export paths and invalid Unity version components.
- Fixed low-contrast editor labels in dark settings and missing English
  translations. GitHub and Godot help is available from the info buttons.
  Adding a Unity project recognizes its root-level ProjectSettings directory.

## Anvil 1.9.1 — Unreleased

- Added a launch profile editor to the experimental GPUI program page. Pick
  a project binary, choose a source, edit arguments and readiness conditions,
  or remove a profile. Save commits the draft; Escape and outside clicks
  discard it. Failed writes leave the draft available for correction.
- Preserved the selected profile across combined renames, additions and
  removals. Empty or duplicate profile names are rejected on save.
- Applied the Windows high-contrast palette to the shell and its input fields.
  Window activation refreshes both high contrast and reduced motion.
- Removed duplicate warnings for an empty global shortcut and the overlapping
  Unity Hub label in the engine settings.
- Documented the Windows release comparison and rollback exercise. The
  standard executable still uses egui pending desktop acceptance.

## Anvil 1.9.0 — Unreleased

- Added Windows tray support to the experimental GPUI shell. `--working PATH
  --tray` starts hidden only for a new writable session. A missing tray icon
  leaves a visible window. Reopening the profile activates the existing owner.
- Connected close-to-tray, explicit exit, running programs, pinned items,
  service logs and stop requests to the Windows tray menu.
- Unified quick launch and Ctrl+K. Search includes program names, aliases and
  commands, with optional English/Russian keyboard layout correction. Cancelling
  restores focus or returns the window to the tray.
- Added shortcut capture, cancellation, clearing and registration feedback.
  Recording a shortcut leaves the saved binding intact until confirmation.
- Shared notification delivery between shells. GPUI routes job and crash
  notifications to the corresponding log by ID and suppresses duplicates.
- Added automatic and manual release checks. Installation of the standard
  egui package over the GPUI executable is disabled. Window creation errors
  now terminate the process so the profile can be reopened.
- The standard executable remains on egui. Windows sign-in startup stays
  outside the GPUI migration checks for now.

## Anvil 1.8.0 — Unreleased

- Connected the experimental GPUI Servers page to the same server engine as
  the default egui application. Both shells share module discovery, SSH host
  verification, deployment checks, progress events and per-machine logs.
- Added machine selection, SSH sign-in forms, cached module status, instance
  selection, maintenance controls, journal and console views. Opening the
  page never initiates an SSH connection.
- Added manifest-driven deployment forms, port conflict recovery and explicit
  prompts for changed host keys and downloads without a checksum. GPUI runs
  one server job at a time and requires a writable working profile.
- Isolated credentials and cached data when the connection target changes.
  Redacted command echoes and failure details, and excluded form values from
  debug output. Demo machines are fictional and cannot connect.

## Anvil 1.7.0 — Unreleased

- The experimental GPUI Forge lists visible projects independently of Deck entries. Libraries can be opened directly. The overview offers filters, Git status and an explicit GitHub refresh.
- Added project summaries, per-project tab selection, dependency reports, local folder and repository sources, and on-demand account and release queries. Both shells use the same GitHub credential lookup.
- Added a sequential build and check queue with progress, exit status, cancellation and a log viewer. The viewer displays the last 500 lines.
- Added storage and build resource readings, an Actions budget, background work summaries and project-specific status cards. SMART and network requests require an editable working profile.
- Added release rules and a confirmation step. Tests and Clippy start on request. The wizard rechecks rules and manifest snapshots before applying the confirmed plan.
- Added the program store for connected projects, local builds, checksum-verified downloads, sequential updates and version activation.
- Added fleet probes and explicit command confirmation. Demo and read-only sessions cannot execute fleet commands.
- The default shell remains egui. Server administration is still available there.

## Anvil 1.6.0 — Unreleased

- The experimental GPUI Deck now reads running processes, local installations, versions and recent runs in Windows working sessions. Demo and file-preview modes cannot control processes.
- Search the virtualized list, navigate with arrows, open an item with Alt+Enter, run with Enter, build from source with Ctrl+Enter or jump to the Forge with Shift+Enter. The row menu manages profiles, pins, ordering and hidden items.
- The item page shows instances, recent exits, logs and installed versions. Retry a crashed profile, switch to an instance or request a stop. Force stop requires a separate confirmation and process identity check.
- Both shells share the run history format and installation reader. Periodic inspection skips installer cleanup and reuses Cargo target paths from the project scan.
- Fixed duplicate rollback of roots and pinned items when saving a working profile fails.
- The default shell remains egui. GPUI does not yet cover store installation, Godot export from source or Unity launch.

## Anvil 1.5.0 — Unreleased

- Introduced `anvil-platform` 0.1.0, a shared Rust crate for desktop integrations with no GUI dependencies.
- Moved Windows sign-in startup registration into the crate. Anvil keeps its existing `Anvil` registry value, quoted executable path, `--tray` flag and Task Manager override handling.
- Moved foreground-window detection into the crate. Anvil still decides when to send notifications and excludes the console and hidden tray windows from foreground detection.
- Added shared Linux and macOS stubs. Queries report unavailable functionality separately from a negative result, and startup changes return an error without modifying system settings.
- Protected unreadable or malformed configuration files from automatic saves, including the first close-to-tray hint. Read-only profiles use the same parser and migrations without writing back.
- Moved global shortcuts, optional tray support, WinRT notifications, single-instance activation, process control, credential storage and disk queries behind `anvil-platform`. Existing portable command fallbacks remain available.
- Shared navigation, profile selection, launch tracking, crash history and background event handling through `anvil-core`. Duplicate launch events no longer create a second history record.
- Expanded the experimental GPUI shell with keyboard navigation, a command palette, status bar, About dialog and a separate component gallery. The shell uses the core translation dictionary; egui is still the default.
- Added an explicit GPUI working profile (`--working <anvil.toml>`): one owner between the egui and GPUI shells, second-launch activation, guarded settings saves, and a full settings screen. `--config` stays read-only and demos stay in memory; launching programs in the GPUI shell is not connected yet.
