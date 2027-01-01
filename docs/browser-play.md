# Play a local game in a browser

Use Browser Play to try a trusted project on the computer where you build it.
The browser displays a canvas and sends controls to a foreground native
companion. The companion runs the project's Rust scripts and renders through
wgpu. You need the project's Rust gameplay crate, engine sources, a suitable
graphics adapter and a modern desktop browser. Native game code and build
scripts run with your account's privileges.

## Start a session

From the engine checkout, try [First Project](../examples/first-project/README.md).

```sh
cargo run -p engine-tooling --bin engine -- browser-play examples/first-project/project.json
```

With a built CLI, use `engine browser-play <path-to-project.json>`. Leave the
terminal open. The first build and graphics startup can take time. After the
first successful frame, the command prints a single JSON readiness line.
Open the full `result.url` in a browser on this computer.

Keep that URL private. Its fragment grants control of the game. The page
removes the fragment from the address bar and keeps the key in memory.
After a page refresh, reopen the original link. Only one tab controls the
session. Close the first tab before switching to another.

## Play and stop

| Control | Effect |
| --- | --- |
| Play | Starts ticking and focuses the canvas. After Stop this loads a fresh game. |
| Stop | Ends gameplay, releases the renderer and shows zero live scripts. The final tick count stays visible. |
| Reload | Rereads the manifest and scene and reapplies native registration. Resumes if playing, otherwise returns to Ready. |
| End session | Asks for confirmation, closes the game and local server, then returns control to the terminal. |

Click or Tab to the canvas to focus it. Use the project's keyboard and mouse
bindings. Tab leaves the canvas. The sidebar shows the project scene, ticks,
attached native script count, most recent gameplay action and pointer position
in the 640 × 360 output. In First Project, tap Right and look for
`move_right`. A project with no visible meshes may produce a blank frame.

The simulation uses 60 Hz steps with limited catch-up. The browser receives
up to about 15 frames per second. Audio mixes offline and stays silent.
The companion forwards keyboard, pointer buttons and wheel movement.
For a complete walk-through see the [player journey](journeys/player/player-02-browser-play.md).

## Build and recovery

- End the session and relaunch the command after changing Rust sources or dependencies.
  Reload can pick up saved scene changes without recompiling Rust.
- The companion calls the game's `configure` hook on each load. It accepts
  editor Play handler registrations, rejects duplicates in the same call
  and releases those handlers when the call returns, even on error.
  Browser Play does not open the editor's message channel.
- The launcher uses the [native compiler](using-the-engine.md) and writes
  generations under `.derived/browser`, with separate saves under
  `.derived/browser/saves`. A matching Git dependency on Farwake is patched
  to the selected engine checkout inside the generated workspace. The
  project's own lockfile stays pinned. The executing engine comes from the
  checkout selected by the CLI or `ENGINE_SOURCE_ROOT`.
- Set `CARGO_NET_OFFLINE=true` to use cached Cargo sources. For long paths
  on Windows, `ENGINE_NATIVE_TARGET_DIR` can select a shorter absolute path
  for generated builds. `ENGINE_RENDER_BACKEND` selects the native graphics API.
- On startup failure, read the CLI diagnostics. After a failed Reload, check
  the terminal, correct the project and choose Reload, then Play.
- Focus loss clears held input. On return, one neutral simulation tick
  precedes new presses. The companion discards stale input after
  600 ms without a sample. Without authenticated traffic the controller
  expires after three seconds, suspending simulation. The server exits after
  five minutes. Choose End session for immediate shutdown. The browser
  companion also watches a pipe from the launcher and shuts down when the
  launcher exits, even if a tab is still polling. On Windows, the watcher
  leaves the idle pipe free for child processes to query.
- The launcher cleans up remaining game processes after the companion exits.
  If cleanup fails, the CLI reports it on stderr and exits with code 3.
  It prints the private readiness URL only once.

## Local connection

The CLI binds an ephemeral port on `127.0.0.1`. It serves only the embedded
page, script and stylesheet. The page sends JSON POST requests to
`/v1/status`, `/v1/input`, `/v1/control` and `/v1/frame`. Each requires the
exact host and origin, the bearer key and a per-tab client ID. Status claims
the controller. An epoch identifies the current game and a sequence number
orders its input samples. A frame request returns the latest RGBA image or
an empty response if there is no newer frame ready.

The browser submits the current hover position and ordered keyboard,
button and wheel events. Each button or wheel event carries its own pointer
position. A sample can contain up to 24 events. The host accepts the whole
sample if it fits the queue of 32 events, otherwise it returns HTTP 429.
One event reaches the simulation per tick. An empty heartbeat keeps
existing holds active. Only a new press can start a hold after focus loss
or timeout. The host discards events waiting longer than 600 ms.

Requests use one connection each, up to eight at once, with 8 KiB for the
request headers, 4 KiB for the body and a two-second socket deadline in
each direction. Local game loading runs separately from those I/O deadlines.
The browser cannot choose another project, request files or run commands.
