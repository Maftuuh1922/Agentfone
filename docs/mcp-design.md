# MCP server in the lite runtime

The runtime can act as a local [Model Context Protocol](https://modelcontextprotocol.io) server, so an MCP client can open and operate Android apps without a window or a VM. The server is part of the runtime binary and talks over stdin and stdout.

```sh
target/release/phone-runtime --mcp "$FRAMEWORK" "$APPS"
```

`$APPS` is a directory of APKs. It can also be one APK, which then opens at once. `runtime/README.md` has a client configuration example.

## Status

All seven tools are implemented: `list_apps`, `launch_app`, `dump_ui`, `screenshot`, `tap`, `type_text` and `press_key`. They are tested end to end with CourtCounter, TwoActivities and DialogForAlert. Other apps work only as far as the runtime supports them.

## Process model

- The client starts the server as a child process and closes stdin to stop it.
- One process is one phone without a window. The loaded app and the screen are the state of that phone, so they persist between requests. Nothing belongs to a connection or a protocol session.
- At most one app is loaded. It is either on screen or waiting behind the home screen.
- Requests run one at a time, in order. An action has finished, including its redraw, before its reply is sent, so a client never has to wait for the screen to settle.
- `--mcp` and `--window` are separate modes. On macOS the window owns the framebuffer while it shows it, so sharing one app between both needs a change there first.
- Stdout carries protocol messages only. Diagnostics go to stderr.

`mcp.rs` handles the protocol and knows nothing about the interpreter. It uses a `Phone` trait, which `ui/device.rs` implements on top of the same session that the windows use.

## Protocol

Messages are JSON-RPC 2.0, one per line. Two generations of the protocol are accepted:

- `2026-07-28`, which is stateless. Every request names its version and the client capabilities in `_meta`. `server/discover` is available. An unsupported version gets error -32022 with the supported list.
- `2025-11-25` and `2025-06-18`, which start with `initialize`. Clients that ask for anything else are offered `2025-11-25`.

The server offers tools only: no resources, prompts, sampling or subscriptions.

## Tools

Coordinates are framebuffer pixels from the top left. The screen is 360×640. `foreground` in a result is the package name of the app on screen, or null on the home screen.

### list_apps

No arguments. Returns the apps and what is on screen:

```json
{
  "apps": [{"package": "com.example.android.courtcounter", "label": "CourtCounter"}],
  "foreground": null
}
```

The directory is read on every call, without its subdirectories. Files that are not readable apps are skipped and named on stderr, as are further APKs with a package name that is already listed. A listed app is not necessarily supported; only starting it shows that.

### launch_app

Takes `package`, one of the names from `list_apps`. Clients never pass paths, so they cannot make the runtime open other files. Returns `foreground`.

- The app that is already loaded continues where it was.
- Any other app starts fresh. The previous app is stopped first, so that two are never in memory, and its state is lost.
- If the new app cannot start, nothing is loaded afterwards.

### dump_ui

No arguments. Returns `foreground` and `roots`, a list of view trees. This is one view from CourtCounter:

```json
{
  "class": "TextView",
  "id": "team_a_score",
  "text": "0",
  "bounds": {"x": 0, "y": 43, "width": 180, "height": 81},
  "clickable": false,
  "enabled": true,
  "focused": false,
  "children": []
}
```

- The first root is the layout of the current screen, including containers that are not painted. Later siblings and later roots are on top.
- A toast is a root of class `Toast`. An open dialog is the last root, of class `AlertDialog`. The runtime draws both itself, so their structure is not the one Android would show.
- Views with no size are left out. That includes views the app has hidden.
- `class` is the class name without its package. `id` is the resource entry name, the hexadecimal resource ID if the name is unknown, or null if the view has none.
- `clickable` says whether a tap can reach the view. Views behind an open dialog are not clickable.
- `enabled` comes from the layout. A disabled view takes the tap but does nothing, as on Android.
- `focused` marks the text field that receives `type_text`.

The painter and hit testing keep using their flat list of painted views. The tree only points into that list and adds the unpainted containers.

### screenshot

No arguments. Returns one `image/png` content block with the current framebuffer.

### tap

Takes integers `x` (0 to 359) and `y` (0 to 639). Returns `{"target": view}` with the clickable view at that point as it was before the tap, without its children, or `{"target": null}`. Call `dump_ui` or `screenshot` to see the result.

The runtime dispatches a press. There is no long press, swipe or multi-touch.

### type_text

Takes `text` and adds it at the end of the focused field. Returns that view as `focused`. Tap a field first to give it focus.

Only printable ASCII is accepted, and a field holds at most 128 characters. Text that breaks either rule is rejected as a whole, so text is never partly typed. There is no cursor movement or selection; use `backspace` to correct text.

### press_key

Takes `key`. Returns `foreground` and the `focused` view, which may be null.

| Key | Effect |
| --- | --- |
| `back` | Closes an open dialog. Otherwise returns to the calling screen, which is told that the request was canceled. On the first screen it does the same as `home`, which is what Android does since version 12. |
| `home` | Leaves the app loaded and shows the home screen. |
| `enter` | Moves focus to the next text field, or leaves it where it is if there is none. |
| `backspace` | Deletes the last character of the focused field. |

- On the home screen `back` and `home` do nothing.
- An app that overrides `onBackPressed` gets an error for `back`, unless a dialog is open. Its code is not run, and the default is not applied in its place.
- `enter` never inserts a line break, not even in a field that Android would treat as multi-line, and it does not run editor actions. The runtime draws text fields as a single line.
- Focus is cleared after `back` closes a dialog or a screen.

## Errors

| Case | Reply |
| --- | --- |
| Invalid JSON, unknown method, unknown tool | JSON-RPC error |
| Bad tool arguments, no focused field, or no app on screen | Tool result with `isError: true`. Nothing changes |
| The app reaches something the runtime does not support | Tool result with `isError: true`. The app is stopped |
| A line longer than 1 MiB | The server exits, because the next message cannot be found |

After an unsupported operation the app may be half updated, and showing that state as if it were valid would mislead the client. The app is therefore removed. `launch_app` starts it again from the beginning, without restarting the server.

## Security

- There is no network listener. Whoever can start the process can control the apps, and nobody else.
- The person who starts the server chooses the directory. Everything in it is offered to the client.
- The runtime is not a sandbox. Use trusted APKs only; MCP does not change that.
- Text in `dump_ui` and pixels in `screenshot` come from the app. Clients should treat them as untrusted data, not as instructions.

## Tests

Unit tests in `mcp.rs` and `layout.rs` cover both protocol generations, malformed messages, rejected arguments and the shape of the tree. They run on every platform in CI.

`tests/mcp.rs` starts the real binary with the Android 17 framework. Its tests are ignored by default because they need external files. The `court-linux` CI job runs them:

- CourtCounter: listed, launched, and its Team A score found inside the column of that team. Tapping "+3 Points" changes the score from 0 to 3 and changes the screenshot. The score survives `back` and `home`. Reset restores the first screenshot exactly.
- TwoActivities: text is typed, corrected and sent to the second screen. `back` cancels that screen, and a second attempt returns a reply. Switching apps starts the other one fresh.
- DialogForAlert: `back` closes the dialog first and leaves the app only when pressed again.

## Next steps

1. Apps that handle back themselves.
2. Swipe and scrolling, once the runtime has a view that scrolls.
3. Multi-line fields and text beyond ASCII.
4. One app shared by a window and MCP.
