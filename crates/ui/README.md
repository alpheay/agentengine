# agentengine-ui

Interface widgets for games. The program describes the interface anew in every frame, the crate lays it out,
routes mouse, keys and gamepad, keeps focus and scroll offsets, and draws into a `Canvas` of `agentengine-canvas`.

```rust
use agentengine_canvas::{Canvas, Fonts};
use agentengine_ui::*;

# fn main() -> agentengine_core::Result<()> {
let mut fonts = Fonts::new()?;
let mut ui = Ui::new(Faces::bundled(&mut fonts)?);
let mut canvas = Canvas::default();
let (mut volume, mut quit, mut playing) = (0.8, false, false);
let mut page = |ui: &mut Ui| {
    ui.anchor(Anchor::Center).width(360).id("menu").panel(|ui| {
        ui.heading("Paused");
        ui.slider("Volume", &mut volume, 0.0..=1.0);
        if ui.primary().button("Resume").clicked() {
            playing = true;
        }
        if ui.button("Quit").clicked() || ui.back() {
            quit = true;
        }
    });
    ui.modal("Quit?", &mut quit, |ui| {
        if ui.autofocus().button("Stay").clicked() {
            ui.close();
        }
    });
};
// For every event of the window. `true`: the interface used it, so the game must not.
ui.input(Event::key(Key::Down));
// Once per frame. Then tessellate `canvas` with `ui.view()`.
ui.frame(&Screen::new(1280, 720, 0.0), &mut fonts, &mut canvas, &mut page)?;

// An agent plays without a picture.
print!("{}", ui.tree()); // menu panel @460,254 360x212 ... volume slider "Volume" = 0.8 focused @482,320 316x40
ui.act("menu/quit", Act::Click)?;
canvas.clear();
ui.frame(&Screen::new(1280, 720, 0.02), &mut fonts, &mut canvas, &mut page)?;
let refusal = ui.act("menu/resume", Act::Click).unwrap_err();
assert_eq!(refusal.cause, "`menu/resume` is covered by the dialog `quit`");
assert!(ui.problems().is_empty());
# Ok(()) }
```

## Describe

- **Ask first, then the widget:** `ui.width(200).tip("Saves").primary().button("Save")` counts for one widget.
- **Containers:** `column`, `row` (with `wrap`), `grid`, `stack`, `panel`, `scroll`, `scope`, `hud`, `modal`. Sizes are
  pixels, `Length::Part` or `Length::Grow`. `anchor` keeps to an edge inside the safe area.
- **Text and pictures:** `label`, `caption`, `heading`, `banner`, `title`, `paragraph`, `rich`, `prompt`, `icon`,
  `image`, `badge`, `progress`, and `canvas` for drawings of the game. A `Run` of a `rich` text can be `waves` or `shakes`.
  `letters(12.5)` before it shows only so many of its letters, for a text that is being said.
- **Controls:** `button`, `icon_button`, `menu_item`, `clickable`, `selectable`, `toggle`, `check`, `radio`, `slider`,
  `track` (only its bar), `stepper`, `number`, `text_field`, `text_area`, `color_picker`, `binding`, `dropdown`, `tabs`,
  `radial`, `slot`. `surface` is a drawing to press and drag on, `hotspot` a place on the picture of the game, such as a
  cell of a board. Delete, the right button or X on a gamepad empties a `binding`.
- **Many things:** `list` and `table` describe only the rows in view. `branch`: part of a tree. `reveal` goes to a row.
- **Above the page:** `tip`, `tooltip`, `context_menu`, `toast`.
- `lend(value)` before `frame` gives widgets of your own what is not in the state. They call `take_lent::<T>()`.
- `Theme` is data. A TOML file names only what differs: `[colors]`, `accent = "#40c0ff"`. With `[pictures]` parts of one
  image take the place of the drawn surfaces: `image = "sprites/skin.webp"`,
  `button = { at = [0, 0, 64, 62], edge = [20, 20, 20, 26], over = [68, 0], down = [136, 0] }`. Corners keep their size.

## For agents

- `tree()` gives path, role, text, value, states and rectangle of every widget. It is `Reflect`, and prints as text.
- `act(path, Act)` goes the way of real input. A refusal says why a player could not do it either. The start of a path
  can be left out when the rest is unique. A row that is scrolled away works too: `items/512/buy`. Its refusal comes
  after the next frame, in `take_refused()`.
- `problems()` lists widgets that are cut, covered, unreadable, tiny, off-screen, badly named or closed to a gamepad.

## Invariants

- The picture of a frame shows what the input before it caused: `frame` runs the description again when something was
  used. So describe from state, and change state only when a response says so.
- A widget is known by the names around it and its label. Give `id` to one whose label changes.
- A page or dialog with something to use always has a focus. A dialog gives it back. What opened last lies on top.
  `hud` and widgets with `no_focus()` never take keys. `autofocus()` says where a page starts. `ui.focus("shop/buy")`
  moves the focus from code: once, also when it is called in every frame, and it waits for a widget that is not there.
- A release goes to whoever got the press, the interface or the game. `taker(&event)` names the widget, and why.
- Lengths are logical pixels of a window of 1280x720 and grow with it. Events and `caret` are pixels of the window.
- Time comes from `Screen::time` only. The same events at the same times give the same pictures.
- After `frame` ask for `cursor`, `caret`, `take_clipboard` and `cues` (sounds). Answer Ctrl+V with `Event::Paste`.

## Test and measure

`cargo test -p agentengine-ui` needs no window and no graphics card.
`cargo run --release -p agentengine-ui --example gallery -- <folder>` draws the pages of a pretend game in three window
sizes, with contact sheets, and prints their problems. `-- cost` measures a frame while the pointer and the wheel move.
Medians on an Apple M5 Pro at 1920x1080:

| Page | Describe, lay out, record | Triangles |
| --- | --- | --- |
| HUD, 30 widgets | 7 us | 29 us |
| Settings, 17 widgets | 6 us | 23 us |
| Table of 10,000 rows | 17 us | 32 us |
| List of 10,000 rows with a button each | 16 us | 24 us |
