# MCP server in the lite runtime

The runtime can act as a local [Model Context Protocol](https://modelcontextprotocol.io) server, so an MCP client can open and operate Android apps without a window or a VM. The server is part of the runtime binary and talks over stdin and stdout.

```sh
target/release/phone-runtime --mcp "$FRAMEWORK" "$APPS"
target/release/phone-runtime --mcp --deterministic --seed 7 "$FRAMEWORK" "$APPS"
```

`--deterministic` fixes the clock and the random stream from `--seed`. `--no-trace` turns off action effects and the timeline. Tracing is on by default for `--mcp`.

`$APPS` is a directory of APKs. It can also be one APK, which then opens at once. `runtime/README.md` has a client configuration example.

## Status

The lite phone implements the tools listed below. They are tested end to end with CourtCounter, TwoActivities, DialogForAlert, a gestures fixture and a crash fixture. Other apps work only as far as the runtime supports them. `engine` values `vm` and `auto` are refused: this binary has no VM.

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
  "long_clickable": false,
  "scrollable": false,
  "enabled": true,
  "focused": false,
  "children": []
}
```

- The first root is the layout of the current screen, including containers that are not painted. Later siblings and later roots are on top.
- A toast is a root of class `Toast`. An open dialog is the last root, of class `AlertDialog`. The runtime draws both itself, so their structure is not the one Android would show.
- Views with no size are left out. That includes views the app has hidden, and views that scrolling has moved completely out of their viewport.
- `bounds` is the visible rectangle on screen. A view that is only partly inside a scrolling viewport is clipped to that viewport.
- `class` is the class name without its package. `id` is the resource entry name, the hexadecimal resource ID if the name is unknown, or null if the view has none.
- `clickable` says whether a tap can reach the view. Views behind an open dialog are not clickable.
- `long_clickable` is true when the view has an `OnLongClickListener`.
- `scrollable` is true when the view can still scroll.
- `enabled` comes from the layout. A disabled view takes the tap but does nothing, as on Android.
- `focused` marks the text field that receives `type_text`.

The painter and hit testing keep using their flat list of painted views. The tree only points into that list and adds the unpainted containers.

### screenshot

No arguments. Returns one `image/png` content block with the current framebuffer.

### tap

Takes integers `x` (0 to 359) and `y` (0 to 639). Returns `{"target": view}` with the clickable view at that point as it was before the tap, without its children, or `{"target": null}`. Call `dump_ui` or `screenshot` to see the result.

A tap is a touch down and up on the same pixel. There is no multi-touch.

### type_text

Takes `text` and adds it at the end of the focused field. Returns that view as `focused`. Tap a field first to give it focus.

UTF-8 is accepted, including a newline. Other control characters are rejected, and a field holds at most 128 characters. Text that breaks either rule is rejected as a whole, so text is never partly typed. There is no cursor movement or selection; use `backspace` to correct text.

### press_key

Takes `key`. Returns `foreground` and the `focused` view, which may be null.

| Key | Effect |
| --- | --- |
| `back` | Closes an open dialog. Otherwise returns to the calling screen, which is told that the request was canceled. On the first screen it does the same as `home`, which is what Android does since version 12. |
| `home` | Leaves the app loaded and shows the home screen. |
| `enter` | Moves focus to the next text field, or leaves it where it is if there is none. |
| `backspace` | Deletes the last character of the focused field. |

- On the home screen `back` and `home` do nothing.
- If the current Activity overrides `onBackPressed`, that method runs first. The default above happens only when the override calls `super.onBackPressed()` or `finish()`. An override that does neither keeps the screen. On the first screen, `super.onBackPressed()` leaves the app loaded, the same as the default. `finish()` on the first screen unloads the app. This follows the older Android rule. Apps that target API 36 or later do not get `onBackPressed` on a real device unless they opt out; this runtime still calls the override.
- `enter` never inserts a line break, not even in a field that Android would treat as multi-line, and it does not run editor actions. The runtime draws text fields as a single line.
- Focus is cleared after `back` closes a dialog or a screen.

### swipe

Takes `x1`, `y1`, `x2`, `y2` and `duration_ms` (0 to 10000). Returns `foreground`.

The runtime sends `MotionEvent` down, then moves about every 16 ms, then up. The times come from `duration_ms`; the call does not wait that long. A pointer that stays inside 8 pixels does not scroll. Past that, the innermost scrolling view on the axis of the drag takes the gesture, the view under the finger gets a cancel, and the content moves with the finger. There is no fling. While a dialog is open, `swipe` is refused.

`getX` and `getY` are relative to the view that receives the event. `getRawX` and `getRawY` are screen pixels.

### scroll

Takes `direction` (`up`, `down`, `left` or `right`) and `amount` in pixels (1 to 10000). Optional `x` and `y` choose the point; they default to the center of the screen. Returns `scrolled`, the pixels actually moved, and `remaining`, the pixels still available in that direction.

`down` and `right` reveal content further in that direction. The runtime picks the innermost `ScrollView`, `NestedScrollView`, `ListView` or `HorizontalScrollView` under the point that can still move on that axis. A `ListView` is filled from `android:entries`. A list filled only from code is not shown. If nothing under the point can scroll that way, or a dialog is open, the call is refused.

### long_press

Takes either `x` and `y`, or `id`. `duration_ms` defaults to 500 and must be from 400 to 10000. The Android long-press timeout used here is 400 ms. Returns `target`, the view under the point, and `handled`.

`handled` is true when the view's `OnLongClickListener` returned true. In that case the release does not click. If the listener returns false, or there is none, the release still clicks, as on Android. An `id` that is missing, ambiguous, or scrolled out of view is refused. While a dialog is open, `long_press` is refused.

### Effects

Every action reply includes `effects` while tracing is on:

- `ui_diff`: views that appeared, disappeared, or changed text, enabled state or bounds.
- `code`: app methods that ran, at most 16. `code_truncated` is true when more ran.
- `state`: app fields that changed, with the old and new integer values.
- `logs`: `Log.d`, `Log.i`, `Log.w` and `Log.e` lines from that action.
- `exception`: null, or the stop message when the app was removed.

`explain_last_action` returns the same object with every recorded method, up to 256.

A CourtCounter tap on "+3 Points" records `MainActivity.addThreeForTeamA` and `displayForTeamA`, and `scoreTeamA` changing from 0 to 3.

### Deterministic mode

Start with `--deterministic --seed N`, or call `phone_start` with `deterministic` and `seed`. The clock starts at 2024-01-01 00:00:00 UTC plus the seed, in milliseconds, and moves only when a gesture advances time. `Random`, `SecureRandom.nextInt` and `UUID.randomUUID` use that seed. Network classes are refused. `Handler` timers are not implemented. Two runs with the same seed and the same actions produced identical `dump_ui`, screenshot bytes and `effects` for CourtCounter, TwoActivities and DialogForAlert.

`record` with `action` `start` or `stop` keeps the replayable phone actions. Host installs, uninstalls, builds and snapshot restores stay off that tape. `replay` runs recorded phone actions again. It refuses host builds, installs, and nested replay. An empty list returns `replayed: 0`.

### Timeline

`timeline` lists the actions since the phone started, numbered from 1, with the effects of each one. `rewind` takes `step` and restores the phone to the state after that step. Step 0 is the state before the first action. Rewind needs deterministic mode. It restores the nearest snapshot at or before that step, then replays the kept actions. Snapshots are taken at step 0, every 8 steps, and immediately after a successful `install_apk`, `uninstall_app`, `build_and_run` or `snapshot_restore`. The abandoned suffix stays visible under `branches` and is not run. Rewind refuses to cross those catalog steps or a snapshot restore, and it never repeats those host changes. After `rewind` to step 5 on CourtCounter, `dump_ui`, the screenshot and the score matched the first visit to that step.

`rewind_to_crash` restores the state before the last stopped action and returns that crash, its effects, and the recorded methods.

### Other tools

| Tool | Arguments | Result |
| --- | --- | --- |
| `tap_element` | `id` or `text`, or both | Same as `tap`, on the unique matching view |
| `wait_for` | `id` or `text`, optional `timeout_ms` | The matching view. Deterministic mode checks once |
| `logs` | none | Last action logs, methods, and exception |
| `phone_start` | `engine`, `deterministic`, `seed` | Restarts the lite phone and clears the timeline |
| `phone_stop` | none | Unloads the app. Actions fail until `phone_start` |
| `phone_status` | none | Engine, readiness, seed, foreground, and `rss_kib` on Linux |
| `phone_reset` | none | `phone_start` with the current seed |
| `snapshot_save` / `snapshot_restore` | `name` | Named in-memory state. Restore is a rewind barrier |
| `install_apk` | `path` | Stages a host APK and replaces that package in the apps directory. A successful replacement unloads that package if it is open |
| `uninstall_app` | `package` | Deletes that APK from the apps directory |
| `stop_app` | none | Unloads the open app |
| `reload` | optional `keep_state` | Opens the current APK again |
| `build_and_run` | `project` | Runs `./gradlew assembleDebug` for at most 120 seconds, installs the debug APK even when Gradle leaves it unchanged, and opens that build |
| `set_network` | `state` `on` or `off` | Turns host networking on or off. The default is off |
| `set_location` | `lat`, `lon`, optional `accuracy` | Sets the shared location fix |
| `play_route` | `file`, `speed` | Plays a GPX track. Each location update advances one point |
| `clear_location` | none | Clears the fix and any playing route |

`install_apk` and `build_and_run` need an apps directory. They read host paths chosen by the caller. The runtime is not a sandbox.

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
- DialogForAlert: `back` closes the dialog first and leaves the app only when pressed again. OK and Cancel run the app listeners and show the matching toast.
- DroidCafe: the FAB opens OrderActivity, and `back` returns to the menu.
- RecyclerView and the ArrayList copy: the list scrolls, a row click marks that word, and the FAB adds a word.
- TwoActivities: `type_text` keeps `café` and a newline.
- Multi-dex fixture (`runtime/multidex`, built by `multidex.sh`): the launcher text comes from `classes2.dex`.
- Gestures fixture (`runtime/gestures`, built by `xml.sh`): a long press that returns true does not click, a long press that returns false still clicks, a swipe is delivered as touch events, and `scroll` moves a `ScrollView`, a `ListView` and a `HorizontalScrollView`. The first `back` runs the app override and stays; the second calls `super` and leaves.
- Deterministic runs of CourtCounter, TwoActivities and DialogForAlert match byte for byte. Rewind restores an earlier CourtCounter screen. The crash fixture (`runtime/crash`) stops on a tap, and `rewind_to_crash` restores the screen from before that tap.
- `tap_element`, `wait_for`, snapshots, `stop_app`, `reload`, `phone_stop` and `build_and_run` are covered with CourtCounter.

## Next steps

1. One app shared by a window and MCP.
2. A fling after a swipe.
