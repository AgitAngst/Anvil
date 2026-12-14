## ADDED Requirements

### Requirement: GPUI slider carries the egui numbers
`anvil-gpui` SHALL provide a controlled `Slider` (palette, element id, accessible name, value and range are mandatory constructor arguments) and `SliderFill` (`Start`/`Center`) matching `anvil-ui` widgets: height 24, track 4 `border_strong` radius 2 with 8px side inset, fill `accent`, knob 14 growing to 16 under cursor/drag with a 2px `card` ring, center mark 2×12 `weak`, level strip 2 `accent_text`, value column at least 44 wide after a 10px gap in mono 12.5 `weak`.

#### Scenario: Click and drag set the value from the track position
- **WHEN** the user clicks or drags on the track
- **THEN** the knob moves to the pointer position inside the 8px-inset track, the value snaps to the grid, focus moves to the slider, and releasing outside the element is healed by the next button-less move over it

### Requirement: Slider keyboard, wheel and step contract
Step SHALL default to span/100, PageUp/PageDown to five steps, Home/End to the edges, wheel to one step per notch without scrolling the page beneath, and the value SHALL snap to the step grid only on movement (focus alone never changes it). Quadratic mode SHALL map position to the square root of the range share while arrows and wheel still step by value.

#### Scenario: Keyboard and wheel move the value by the grid
- **WHEN** the slider is focused and the user presses Right/Up, PageUp, Home or scrolls the wheel over it
- **THEN** the value moves by one step, one page step, to the start, or by wheel notches — each time exactly one `on_change` call with the snapped value, and no page scroll occurs

### Requirement: Slider accessibility by construction
The slider constructor SHALL set role `Slider` with the mandatory name, minimum, maximum, current numeric value and step; a `.text()` value SHALL also be exposed as the text value. `Increment`/`Decrement` accessibility actions SHALL move by one step and `SetValue` SHALL snap to the grid.

#### Scenario: Screen reader adjustment
- **WHEN** assistive technology sends Increment over the slider node
- **THEN** the value increases by exactly one step through the same `on_change` core as keyboard input, and a repeated identical value sends no event

### Requirement: Disabled and dimmed sliders
A disabled slider SHALL stay in the tree with role, name and value but SHALL NOT take focus, a Tab stop, pointer cursor or any input; a dimmed slider SHALL still work with `faint` fill and no level strip. The palette SHALL be a mandatory constructor argument — there is no default theme.

#### Scenario: Disabled slider keeps its node but takes no input
- **WHEN** a disabled slider is shown and the user tabs through the page or clicks it
- **THEN** the slider node keeps its role, name and value, yet it gets no Tab stop or focus and sends no value change

### Requirement: GPUI card frame and divider carry the egui numbers
`anvil-gpui` SHALL provide `Card` (fill `card`, 1px `border`, radius 10, padding 16), `card_frame_style` with the same three tokens, and `Divider` (1px `border` line, explicitly decorative with no node).

#### Scenario: Card frame tokens in both themes
- **WHEN** a card is rendered in the light and in the dark theme
- **THEN** its fill, border and radius come from the palette tokens above and the divider draws a plain 1px line with no accessibility node

### Requirement: Banner carries the egui numbers and tone mapping
`anvil-gpui` SHALL provide `Banner` (soft tone fill, tone stroke at 0.35 alpha, padding 14×10, icon 18, semibold 14 title, 13.5 `weak` text truncated to one line with the full text in the node description, actions on the right). Banner tone SHALL map to the same colors and icons as egui `Tone` and SHALL use role `Alert` for Danger and `Status` otherwise.

#### Scenario: Banner over light and dark themes
- **WHEN** a banner of any tone is shown in either theme with any of the six accents
- **THEN** its title and text hold at least 4.5:1 contrast on the soft fill over both `bg` and `card`, and its icon at least 3:1 — proven by the contrast tests, not by eye

### Requirement: Empty state and named containers
`anvil-gpui` SHALL provide `EmptyState` (44 `raised` circle, 22 `weak` icon, 24/10/24 spacing, semibold 15 heading, 13 `weak` text). Named containers SHALL require a non-empty accessible name at construction in release builds too.

#### Scenario: Empty name cannot be built silently
- **WHEN** a caller constructs a named container with an empty accessible name
- **THEN** construction fails immediately, in debug and release alike

### Requirement: Example and dictionary cover RU/EN and both themes
The kit examples SHALL include a slider/container page switching theme and RU/EN on the fly, and every example string SHALL exist in the kit dictionary RU/EN (test completeness holds for the new keys). No new colors, sizes or motion steps SHALL be introduced; numbers already documented in `docs/STYLE.md` §4/§7 stay the single source for both kits.

#### Scenario: Language switch in the example
- **WHEN** the example language switches RU→EN with sliders on screen
- **THEN** slider names, banner text and empty-state text switch immediately with no layout jump of the tracks (the value column width keeps the track stable)
