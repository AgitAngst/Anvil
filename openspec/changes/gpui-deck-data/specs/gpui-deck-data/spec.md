## ADDED Requirements

### Requirement: One deck item source for both shells
Both shells SHALL build Deck items through `anvil_core::deck::items_from_inputs` and order them through `anvil_core::deck::ordered_items`, so keys, roles, names, captions, marks, groups and row order are identical for the same inputs and settings. Two documented exceptions: the egui screen caches row order while the Deck is shown (S7 in deck-parity.md); the GPUI shell recomputes order when it (re)loads — it has no live screen cache. Also S2: egui's `visible()` pre-orders projects by last-commit time, while the shared source scans by path — so at a full tie of deck sort keys the relative row order may differ between shells; the tie-break itself (stable, input order) is shared. Duplicate item keys SHALL NOT be collapsed by `ordered_items` (each instance keeps its own position, matching egui's stable sort of instances). The egui app SHALL keep its existing API (`deck::items`, `deck::role`) as adapters; `anvil.toml` format SHALL NOT change.

#### Scenario: Same fictional inputs in both shells
- **WHEN** the egui adapter and the GPUI demo feed equivalent project inputs with the same `DeckSettings`
- **THEN** the resulting ordered `Item` lists are equal, including pinned/removed/launched semantics

#### Scenario: Equal sort keys keep input order
- **WHEN** items tie on group, self flag, pin position, launched stamp and lowercased name
- **THEN** their relative input order is preserved (stable sort, no extra tie-break)

### Requirement: GPUI shell deck is a read-only demo
The GPUI shell SHALL show the Deck built from fictional in-memory inputs and a demo `Config`. It SHALL NOT open the owner's real `anvil.toml`, SHALL NOT save any config, and SHALL NOT launch any program from the list. `--demo-empty` SHALL show the empty Deck. GPUI remains off by default in the Anvil app.

#### Scenario: Clicking a demo row
- **WHEN** the user selects a row in the GPUI demo deck
- **THEN** only selection changes: nothing is launched, saved or read from disk

#### Scenario: Empty demo
- **WHEN** the shell runs with `--demo-empty`
- **THEN** an empty-deck state is shown instead of rows, with no error

### Requirement: Hidden and missing inputs mirror the egui deck
Hidden projects, `hidden = true` binaries and `Tool` role binaries SHALL produce no Deck item; projects whose metadata or engine info is not read yet and plain `Git` projects SHALL produce no item and no error. Orphaned `pinned`/`removed`/`launched`/`aliases`/`profile` entries for missing items SHALL survive a config round-trip unchanged (duplicates included).

#### Scenario: Broken config file stays untouched
- **WHEN** config text is broken TOML and loaded through the core (`config::load`)
- **THEN** loading returns default config plus an error, and the file bytes are unchanged by loading
- **AND** in the GPUI shell's real mode (next requirement) the load error is shown in the window; in demo mode the shell does not open the file at all (proved only by the core test, not by a shell run)

### Requirement: Real read-only config source in the GPUI shell
With an explicit `--config <path>` the GPUI shell SHALL read that file once and parse it through the shared core parser (`config::parse`, the second half of `load`, reused without duplication and without changing egui's `load`), then build its Deck from the shared local source (`anvil_core::source`: scan of `roots`, `cargo metadata` offline with `--locked` on the GPUI path only so a lockfile is never created or updated, engine versions from disk, `hidden` applied). Without `--config` it SHALL keep showing demo data. The shell SHALL NOT save the config, launch projects, or use the network in either mode. The single source of shell settings SHALL be `config.common` (theme/language switches mutate it directly; no cloned settings copy).

#### Scenario: Config content drives the deck on reopen
- **WHEN** the shell is reopened with a config file whose deck settings (pinned/removed/hidden) or roots differ
- **THEN** deck composition and order change accordingly, identically to the egui deck for the same inputs

#### Scenario: Broken and missing config in real mode
- **WHEN** the real-mode config is broken TOML or unreadable
- **THEN** the window shows the load error and starts from core defaults with **empty roots** (no guessed/implicit roots, no scan); the file bytes are unchanged after the run
- **WHEN** the real-mode config path explicitly given does not exist
- **THEN** roots are empty and the deck is empty — no `guess_root` behaviour and no scan of neighbouring directories (a typo in the path must not become a scan of other projects); no load error is shown and the file is not created. The egui app's first-run guessing in the shared core loader is unchanged.

### Requirement: Shared deck row look and recent runs (T10/T11)
Both shells SHALL compute the row look (`chip/state/main/port/badge/own`, copy priority own-from-code → tracked → first, chip by the running copy, main action by the instance) and the "Recent" list (top 4 by `ended.unwrap_or(started)`, no filtering by current items, name/profile from the run, neutral Window mark for a missing item) through `anvil_core::deck_state`, fed by shell-collected snapshots. A missing snapshot entirely (`live = false`) SHALL render "unknown" — it SHALL NOT be shown as "not installed" or "not running". Actions themselves (launch, seen, profile save) stay in the egui shell; the core decides nothing executable.

#### Scenario: Own code copy vs installed builtin
- **WHEN** an installed item has a tracked from-code copy running and another untracked copy present
- **THEN** the look picks the from-code copy: chip from its run source, main Focus/Journal, port (service only) from the run's profile

#### Scenario: Recent run whose item is gone
- **WHEN** a run's key is not among the visible items (removed/hidden/missing project)
- **THEN** the run still appears in Recent with the neutral Window mark and name/profile from the run itself

#### Scenario: No snapshot in GPUI real mode
- **WHEN** the GPUI shell runs with `--config` (no process/install/history snapshot is read)
- **THEN** rows show the unknown state with no main action offered, and the header shows no running counters

### Requirement: Theme, language and focus preserved in the shell
The shell SHALL keep the core `CommonSettings` semantics: `System` follows the GPUI window appearance, explicit `Light`/`Dark` wins, RU/EN switch immediately (core dictionary at the shell boundary), and Tab stops and their cycle are unchanged from before this step.

#### Scenario: Language and theme switches
- **WHEN** the user clicks theme or language in the shell header (live window)
- **THEN** the deck titles and palette update at once, row order and selection stay the same, and nothing is written to disk; Tab/Shift+Tab cycle continues through header segments, sections and deck rows
