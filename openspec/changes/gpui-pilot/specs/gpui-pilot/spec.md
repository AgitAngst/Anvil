## ADDED Requirements

### Requirement: Autonomous stand
The pilot SHALL live in `tools/gpui-pilot` as its own Cargo workspace with its own lockfile, and SHALL NOT change the Anvil app, the kit, their versions or the root Cargo files.

#### Scenario: Independent build
- **WHEN** the stand is built from `tools/gpui-pilot`
- **THEN** `gpui-pilot` and `eframe-pilot` each build on their own (`cargo build -p <name>`) without building the Anvil workspace

### Requirement: Same scenario, fictional data
Both programs SHALL show the same window and the same list of 1000 fictional items, a search field, theme (light/dark) and language (RU/EN) switches, and a status line, using shared data and strings from `pilot-shared`.

#### Scenario: Cyrillic search
- **WHEN** the user types «АЛЬФА» in the search field
- **THEN** the list shows only items matching case-insensitively, in both programs

#### Scenario: Theme and language
- **WHEN** the user switches theme or language
- **THEN** the change applies immediately in both programs, with no other change to the list

### Requirement: Background wake without polling
Each program SHALL wake its UI once from a background event about 4 seconds after start, and SHALL NOT request frames or repaint timers on a schedule. With the keyboard focus off the search field, the frame counter SHALL stop growing; a blinking `TextEdit` caret in eframe while that field is focused is a separate, allowed frame source.

#### Scenario: Idle
- **WHEN** no input has happened for several seconds after the background event and the search field is not focused
- **THEN** the frame counter in the status line stops growing in both programs

### Requirement: Reproducible comparison
The stand SHALL provide a scripted way to compare startup to the first frame or window, idle RAM/CPU, and a documented manual scroll run; every number SHALL name its approximation as described in `docs/GPUI.md`.

#### Scenario: Approximation named
- **WHEN** `PILOT_FIRST_FRAME` is reported
- **THEN** `docs/GPUI.md` states it measures from `main` entry to the first frame, excluding process creation
