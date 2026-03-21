# XML-RPC Client GUI (Rust + GPUI) — Agent Reference

## Purpose
Use the current GPUI desktop app as the basis for an XML-RPC client GUI. The app should support creating saved XML-RPC server connections, connecting to a server, introspecting methods on connect, browsing available RPC methods, and calling them from a method-aware UI. Do not add new dependencies without explicit confirmation.

## Product Summary
The application is an XML-RPC desktop client for developers who need to inspect and call remote procedures exposed by an XML-RPC server. Core capabilities should include:
- Manage multiple saved server connections.
- Connect to an XML-RPC endpoint over HTTP or HTTPS.
- Run XML-RPC introspection when connecting.
- Show a browsable list of available methods.
- Display method help, signatures, and parameter hints when available.
- Build requests in a structured UI rather than a raw XML-only editor.
- Execute method calls and show formatted responses and faults.
- Keep per-connection call history and basic diagnostics.
- Preserve theme and client settings locally.

## Primary User Flows
1. **Create Connection**: From the sidebar, add a connection with name, endpoint, and optional basic-auth credentials.
2. **Connect & Introspect**: Connect to the server; run XML-RPC introspection and cache discovered methods.
3. **Browse Methods**: Filter and select a method from the introspected method list.
4. **Call Method**: Fill in parameter values using metadata-aware controls and execute the call.
5. **Inspect Result**: View formatted result payloads or XML-RPC faults; copy request/response details if needed.
6. **Settings**: Adjust theme, timeout, response formatting, and other client behavior.

## Functional Areas
- **Connection Management**
  - Saved connection list, create/edit dialog, connect/disconnect.
  - Endpoint URL, optional auth, future transport settings if needed.
- **Introspection**
  - `system.listMethods`
  - `system.methodSignature`
  - `system.methodHelp`
  - Graceful fallback when a server exposes partial or no introspection support.
- **Method Browser**
  - Search/filter methods.
  - Method details panel with signature/help/parameter hints.
- **Call Builder**
  - Structured parameter editor derived from introspection data when possible.
  - Raw request fallback for ambiguous or unsupported signatures.
- **Response Viewer**
  - Pretty-printed response body, faults, and basic metadata such as duration.
- **History & Diagnostics**
  - Per-connection call history.
  - Connection and invocation errors surfaced in the UI.
- **Settings**
  - Language, theme, default response format, timeout, response size limit, pretty print.

## Non-Goals / Constraints
- Do not reintroduce MQTT concepts, models, or runtime code.
- Do not add dependencies without explicit user approval.
- Do not generate new GPUI components when the existing library can express the UI.

## Current Codebase State
- The previous MQTT-specific runtime, models, and publish/subscribe UI have been removed.
- The app now persists XML-RPC connection records and XML-RPC-oriented settings.
- The main workspace is organized around:
  - connection list and connection editor dialog
  - method browser with separate manual and introspected sections
  - manual method editor dialog
  - request/response panels managed from the main app state
- XML-RPC connect, introspection, and method execution plumbing already exist in `src/xmlrpc_engine.rs`.
- The app thread pumps XML-RPC runtime events back into UI state from `src/app.rs`.
- Introspection currently attempts:
  - `system.listMethods`
  - `system.methodSignature`
  - `system.methodHelp`
- Manual methods are persisted, and introspected methods are kept in runtime UI state.
- Per-connection call history is modeled and persisted in settings.
- Theme and client settings persistence are implemented.

## Repository Structure
- `Cargo.toml`
  - Workspace lint configuration and Rust dependencies.
  - Current XML-RPC-related dependencies already include `dxr`, `dxr_client`, `tokio`, `serde`, and GPUI crates.
- `src/main.rs`
  - Application entrypoint.
  - Initializes GPUI and watches `src/` for theme files through `ThemeRegistry::watch_dir("./src")`.
- `src/app.rs`
  - Main application controller and window composition.
  - Owns UI state, settings runtime, dialog launching, XML-RPC event handling, request execution, and persistence triggers.
  - Should primarily make domain/runtime decisions, then delegate reusable UI-state transitions to methods on `AppUiState`, `ConnectionsViewState`, or `ConnectionSummary`.
- `src/model.rs`
  - XML-RPC domain models including connection drafts, RPC methods, parameters, call history, theme, language, and response format settings.
- `src/ui_state.rs`
  - Transient UI state for active section, selected connection/method, request/response text, and connection summaries.
  - Preferred home for reusable UI-state transitions such as selection resets, request lifecycle updates, recall flows, and per-connection history/connect state helpers.
- `src/settings.rs`
  - Loads and saves settings plus saved connections to `~/.config/xml-rpc-gpui/settings.conf`.
  - Applies selected themes from the theme registry.
- `src/xmlrpc/engine.rs`
  - Background XML-RPC runtime using `dxr_client`.
  - Manages connect/disconnect, introspection, RPC calls, event emission, and response formatting helpers.
- `src/ui.rs`
  - UI module exports.
- `src/ui_helpers.rs`
  - Shared UI helper trait(s).
- `src/ui/connection_list.rs`
  - Sidebar list delegate for saved connections with context-menu actions.
- `src/ui/connection_editor.rs`
  - Create/edit connection dialog.
- `src/ui/method_list.rs`
  - Method browser delegate with search and separate manual/introspected sections.
- `src/ui/method_editor.rs`
  - Create/edit manual method dialog with parameter editing support.

## Verified Local Status
- `cargo build` succeeds in the current repository state.

## Remaining Gaps
- The app still needs a fuller method-aware call builder rather than relying primarily on request-body text entry.
- Method details and parameter hints are present in the model/runtime path but still need stronger UI presentation.
- Introspection fallback behavior exists, but the UX for partial or missing introspection support still needs refinement.
- Response inspection and diagnostics are functional at a basic level but not yet a polished final workflow.

## State Management Boundary
- `src/app.rs`
  - Decides what should happen next:
    - which connection or method should be selected
    - what request body or response text should be shown
    - how runtime events map to UI outcomes
  - Should avoid manually mutating many UI-state fields in sequence when that sequence represents a reusable transition.
- `src/ui_state.rs`
  - Owns reusable UI-state transitions:
    - selecting or clearing the active connection
    - selecting a method and synchronizing its request template
    - starting or finishing requests
    - recalling a previous request into the editor
    - resetting workspace state when a connection is removed
- `ConnectionSummary`
  - Owns per-connection mutations:
    - connect/disconnect flags
    - introspected method replacement
    - bounded call-history insertion
- Boundary rule
  - `app.rs` should compute values such as selected method IDs, matched history methods, request templates, and formatted response strings.
  - `ui_state.rs` should apply those values through named transition methods instead of scattered field assignments.

## Initialization
1. `cargo build` to verify the project compiles if dependencies are available locally.
2. Theme files are loaded from `src/` via `ThemeRegistry::watch_dir("./src")`.
3. Settings persistence uses `~/.config/xml-rpc-gpui/settings.conf`.
4. XML-RPC models should live in `src/model.rs`.

## Near-Term Plan
1. Implement an XML-RPC runtime around `dxr_client`.
2. Connect and run introspection on successful connection.
3. Map introspection results into method and parameter metadata models.
4. Drive the method browser and call builder from introspected metadata.
5. Execute calls and render structured results and faults.
6. Persist per-connection metadata and call history as appropriate.
