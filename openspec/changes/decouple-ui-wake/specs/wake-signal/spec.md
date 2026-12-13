## ADDED Requirements

### Requirement: Shared wake signal
Anvil SHALL provide one shared wake type (`crate::wake::Wake`, an `Arc` of a `Send + Sync` closure) created once in the app from the UI context as a repaint request for the root viewport, and SHALL hand clones of that same signal to every background producer that only needs to wake the window.

#### Scenario: Hidden window is woken
- **WHEN** a background producer finishes work while the window is hidden in the tray
- **THEN** the shared signal requests a repaint of the root viewport and the hidden window processes the event

### Requirement: Event before wake
Each background producer SHALL deliver its event to the channel before invoking the wake signal, so the window never wakes to an empty channel.

#### Scenario: Wake drains a delivered event
- **WHEN** a producer sends an event and then wakes
- **THEN** a receiver drained at wake time already contains that event

### Requirement: No UI context in detached producers
The project worker, the job runner, the runs hub and the tray SHALL accept the wake signal instead of the UI context and SHALL NOT depend on the UI toolkit context type.

#### Scenario: Tray request wakes the window
- **WHEN** the user picks a tray menu item or clicks the tray icon
- **THEN** the request is sent to the app channel and the wake signal is invoked, with no UI context involved

### Requirement: Other context consumers unchanged
Producers that use the UI context for more than waking (styles, theme, language) SHALL keep receiving the context in this change; only waking is decoupled.

#### Scenario: GitHub and deps flows
- **WHEN** the GitHub or dependencies threads report results
- **THEN** they behave as before, still holding the UI context they were created with
