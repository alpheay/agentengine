# agentengine-platform

The window, input and folders of a desktop game, and runs without a window.

- Call `run_with_simulation` once on the main thread. The presentation factory
  receives a typed command sender. The worker owns its receiver and must exit
  on disconnect. Drop all senders when the app closes. `run` is available
  when the caller already manages its simulation worker.
- `App::ready` receives a `Desktop` with an Arc<Window> for surface creation.
  `App::input` gets physical key codes, text, pointer, gesture, gamepad, focus
  and size events. `App::draw` returns false to exit. The GPU chooses vsync.
  Window size and cursor coordinates use physical pixels. Resize also carries
  the display scale. Use `Desktop` for borderless fullscreen and cursor modes.
  `Input::Key` also has the label of the key in the layout of the player. The text of a
  key follows it at once, and `Input::Paste` follows Cmd+V or Ctrl+V on every system, also with Alt, with
  `repeat` while the key is held. On a Mac a click with Control is the right button. `Input::Modifiers`
  tells the state of Shift, Control, Alt and Command after every change, also after one
  outside the window. A second press carries `Input::Button.double`. On macOS Cmd+Q delivers
  `Input::Quit` before the app drops and the worker joins.
- Motion looks smooth if every picture shows what the player did just before it, and is drawn for an even moment:
  - `App::wait` runs before the input of each picture. Get the next picture of the window there
    (`get_current_texture`), not in `draw`. That saves one or two refreshes between the mouse and the screen.
  - `Beat::picture` turns the uneven moments at which pictures begin into even ones. Use it for `dt` and to place
    a picture between two ticks. `Beat::ahead` gives the `desired_maximum_frame_latency`.
  - Turn the camera by all motion so far, also by what no tick has consumed yet. A camera that turns only with
    the ticks stutters on a fast screen.
  - `Desktop::refresh` is the time between two refreshes. A frame limit near it fights with the vsync, so use one.
- `KEY_*` and `key_name` preserve Godot bindings. Both sides of a modifier
  share a code. `Held` clears on focus loss. Pad events use Godot button and
  axis numbers, with positive Y down. Pads share the menu input stream.
  `Clipboard` supports text. `Desktop::rumble(strong, weak)` moves the motors of all
  pads until the next call. `can_rumble()` is false on macOS. There is no file dialog.
- `GameFolders { name, old }` names a game and the folders of its players. `NAME` below is
  its name in capitals. `Profile::open`, `Profile::for_run` and `Headless::new` use a disposable
  directory or the launcher's explicit `NAME_PROFILE`. Empty overrides fail.
  Keep the profile alive while using its path. Only the main function of a shipped game
  calls `open_game` to opt into persistent saves. Set `NAME_TESTING=1` for tests, captures
  and benchmarks. This overrides opt-in, and direct `real_folder` or `old_folder` calls
  panic. `old` is where an older version kept its files. It offers read-only import
  operations. Overrides are checked against both profile
  trees, including filesystem aliases and the Unix login account home.
- `open_game` locks `name.lock` in the profile until the process ends, and fails
  if another game has it. `hold` does the same for an explicit profile. On a disk without
  locks the game runs, and `held` is false.
- `local_stamp` is the local time for the name of a file.
- `Desktop::mouse_mode` cannot fail. If the system refuses, the window asks again before
  every picture.
- Feed tick-stamped input through `Headless::through`. Equal-tick events
  preserve insertion order. This path never starts winit or gilrs.

Run `cargo test -p agentengine-platform`. The optional hidden window test exercises
macOS main-thread startup, resize, redraw, worker messaging and shutdown.
It posts Cmd+Q to its private AppKit queue and has a 1.5 second watchdog.

```sh
cargo run -p agentengine-platform --example window_smoke
```

Godot emits a Unicode replacement character
when encoding the KEY_SPECIAL bit flag as text. Windows uses Windows and Alt
for the Meta and Alt labels, following Godot's core/os/keyboard.cpp.

On an idle Mac only, run the example with `-- pointer` to check capture in a
visible window. It sends an 8192-point movement only to the test process,
checks the system cursor after each change of mode and full screen, then
releases it and restores its original position. The watchdog is eight seconds.
