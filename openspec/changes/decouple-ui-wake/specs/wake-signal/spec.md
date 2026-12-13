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

#### Scenario: Updater and the showing layer
- **WHEN** the updater or the window's own timer needs the UI context
- **THEN** it behaves as before, still holding the context it was created with

### Requirement: Every background-only producer takes the wake signal
A producer that would use the UI context only to request a repaint SHALL accept the shared wake signal instead, and SHALL NOT hold the UI context for that purpose. This covers the GitHub and dependencies threads, source cloning, and the app's own background work: fleet check, fleet command, resources, work, guard, port check, soft stop and forced stop.

#### Scenario: GitHub and deps report results
- **WHEN** the GitHub or dependencies threads report results
- **THEN** they send the event to their channel and invoke the wake signal, with no UI context involved

#### Scenario: Fleet check wakes the window
- **WHEN** the fleet thread finishes checking its entries
- **THEN** it sends the status event and invokes the wake signal, keeping its 30-second timer unchanged

### Requirement: One wake type
The project SHALL declare the wake type once (`crate::wake::Wake`); a second alias for the same signal SHALL NOT exist, and the servers state SHALL use that shared type.

#### Scenario: Servers state receives the shared signal
- **WHEN** the app creates the servers state
- **THEN** it passes a clone of the same shared wake signal, with no separate servers-local type

### Requirement: Window timers and viewport commands keep the UI context
Timed repaint requests, viewport commands, input reading and the updater SHALL keep using the UI context; the wake signal SHALL NOT replace them in this change.

#### Scenario: Timed repaint stays on the context
- **WHEN** a view asks to be repainted after an interval
- **THEN** the request goes through the UI context as before
