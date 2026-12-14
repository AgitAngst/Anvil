## ADDED Requirements

### Requirement: One deck item source for both shells
Both shells SHALL build Deck items through `anvil_core::deck::items_from_inputs` and order them through `anvil_core::deck::ordered_items`, so keys, roles, names, captions, marks, groups and row order are identical for the same inputs and settings. The egui app SHALL keep its existing API (`deck::items`, `deck::role`) as adapters; `anvil.toml` format SHALL NOT change.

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
- **WHEN** config text is broken TOML and loaded through the core
- **THEN** loading returns default config plus an error, and the file bytes are unchanged by loading or by running the read-only shell

### Requirement: Theme, language and focus preserved in the shell
The shell SHALL keep the core `CommonSettings` semantics: `System` follows the GPUI window appearance, explicit `Light`/`Dark` wins, RU/EN switch immediately (core dictionary at the shell boundary), and Tab stops and their cycle are unchanged from before this step.

#### Scenario: Language and theme switches
- **WHEN** the user switches language or theme in the shell header
- **THEN** the deck titles and palette update at once, row order and selection stay the same, and nothing is written to disk
