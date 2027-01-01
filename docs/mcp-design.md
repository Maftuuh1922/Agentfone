# MCP server in the lite runtime

The runtime can act as a local [Model Context Protocol](https://modelcontextprotocol.io) server, so an MCP client can see and operate an Android app without a window or a VM. The server is part of the runtime binary and talks over stdin and stdout.

```sh
target/release/phone-runtime --mcp "$FRAMEWORK" "$APK"
```

## Status

| Tool | State | Purpose |
| --- | --- | --- |
| `dump_ui` | Implemented | List the views on screen |
| `screenshot` | Implemented | Return the screen as a PNG |
| `tap` | Implemented | Press one pixel |
| `press_key` | Designed | Back or home |
| `type_text` | Designed | Type into the focused field |
| `list_apps` | Designed | List the apps the client may start |
| `launch_app` | Designed | Start one of those apps |

`tools/list` returns only the implemented tools. Only CourtCounter is tested end to end.

## Process model

- The client starts the server as a child process and closes stdin to stop it.
- One process runs one app, headless. The app and its screen are the state of the device, so they persist between requests. Nothing belongs to a connection or a protocol session.
- Requests run one at a time, in order. A tap has finished, including its redraw, before its reply is sent, so a client never has to wait for the screen to settle.
- `--mcp` and `--window` are separate modes. On macOS the window owns the framebuffer while it shows it, so sharing one app between both needs a change there first.
- Stdout carries protocol messages only. Diagnostics go to stderr.

`mcp.rs` knows nothing about the interpreter. It uses a small `Phone` trait with `views`, `tap` and `png`, which `ui.rs` implements on top of the same session that the windows use.

## Protocol

Messages are JSON-RPC 2.0, one per line. Two generations of the protocol are accepted:

- `2026-07-28`, which is stateless. Every request names its version and the client capabilities in `_meta`. `server/discover` is available. An unsupported version gets error -32022 with the supported list.
- `2025-11-25` and `2025-06-18`, which start with `initialize`. Clients that ask for anything else are offered `2025-11-25`.

The server offers tools only: no resources, prompts, sampling or subscriptions.

## Tools

Coordinates are framebuffer pixels from the top left. The screen is 360×640.

### dump_ui

No arguments. Returns `{"views": [...]}` in paint order, so the last view is on top. One entry from CourtCounter:

```json
{
  "class": "Button",
  "id": null,
  "text": "+3 Points",
  "bounds": {"x": 24, "y": 124, "width": 132, "height": 48},
  "clickable": true
}
```

- `id` is the resource entry name, such as `team_a_score`. It is the hexadecimal resource ID if the name is unknown, and null if the view has none.
- `clickable` says whether the runtime delivers a tap to the view. Views behind an open dialog are not clickable.
- The list is flat. The runtime drops most layout containers after measuring, so there is no tree to return yet. When the runtime keeps them, each view can gain an optional `parent` index without breaking clients.

### screenshot

No arguments. Returns one `image/png` content block with the current framebuffer.

### tap

Takes integers `x` (0 to 359) and `y` (0 to 639). Returns `{"target": view}` with the clickable view at that point as it was before the tap, or `{"target": null}`. Call `dump_ui` or `screenshot` to see the result.

The runtime dispatches a press. There is no long press, swipe or multi-touch.

### press_key (designed)

Takes `key`, either `back` or `home`. Back closes an open dialog, or else finishes the current Activity and returns to its caller. Home leaves the app running and returns to the app list. Both need Activity lifecycle support that the runtime lacks, and back must not be faked by restarting the app.

### type_text (designed)

Takes `text`, which goes to the focused field. It fails when no field has focus. The first version should accept printable ASCII, which is what the window keyboard path accepts, and reject the whole string otherwise, so that text is never partly typed.

### list_apps and launch_app (designed)

`list_apps` returns the package name and label of each available app. `launch_app` takes one of those package names, and stops the running app first.

Available apps come from a directory that the person starting the server names on the command line. Clients pass package names, never paths, so that a client cannot make the runtime open other files. Starting a second app in one process also needs the interpreter's per-app state to be reset.

## Errors

| Case | Reply |
| --- | --- |
| Invalid JSON, unknown method, unknown tool | JSON-RPC error |
| Bad tool arguments, such as a tap off screen | Tool result with `isError: true`. The app is not touched |
| The app reaches something the runtime does not support | Tool result with `isError: true`. The app is stopped |
| A line longer than 1 MiB | The server exits, because the next message cannot be found |

After an unsupported operation the app may be half updated, so every later tool call fails until the server is restarted. Showing that state as if it were valid would mislead the client.

## Security

- There is no network listener. Whoever can start the process can control the app, and nobody else.
- The runtime is not a sandbox. Use trusted APKs only; MCP does not change that.
- Text in `dump_ui` and pixels in `screenshot` come from the app. Clients should treat them as untrusted data, not as instructions.

## Tests

- Unit tests in `mcp.rs` use a fake phone. They cover both protocol generations, malformed messages, rejected arguments, and the stopped state. They run on every platform in CI.
- `tests/mcp.rs` starts the real binary with the Android 17 framework and CourtCounter. It finds the left "+3 Points" button with `dump_ui`, taps its center, and checks that Team A goes from 0 to 3 while Team B stays at 0. It also checks that the screenshot changes, and that Reset restores the first one exactly. It is ignored by default because it needs external files. The `court-linux` CI job runs it.

## Next steps

1. `type_text`, which can reuse the existing key path.
2. `press_key` back, for dialogs and for returning from a second Activity.
3. `list_apps` and `launch_app`, with per-app state reset.
4. View parents in `dump_ui`.
5. One app shared by a window and MCP.
