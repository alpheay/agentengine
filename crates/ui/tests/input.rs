//! What a player does with mouse, keys and gamepad.
mod common;
use agentengine_core::Vec2;
use agentengine_ui::*;
use common::*;

#[test]
fn a_click_is_told_once_and_shows_in_the_same_frame() {
    let mut stage = stage();
    let mut count = 0;
    let mut page = |ui: &mut Ui| {
        if ui.button("More").clicked() {
            count += 1;
        }
        ui.id("count").label(format!("Count {count}"));
    };
    stage.frame(&mut page);
    stage.click("more");
    stage.frame(&mut page);
    assert_eq!(stage.text("count"), "Count 1");
    stage.frame(&mut page);
    assert_eq!(stage.text("count"), "Count 1");
    // Several clicks between two frames are not lost either.
    stage.click("more");
    stage.click("more");
    stage.frame(&mut page);
    assert_eq!(stage.text("count"), "Count 3");
}

#[test]
fn the_pointer_is_over_a_widget_in_the_same_frame() {
    let mut stage = stage();
    let mut over = Vec::new();
    let mut page = |ui: &mut Ui| {
        over.clear();
        for name in ["a1", "b1"] {
            if ui.width(80).height(80).hotspot(name).hovered() {
                over.push(name);
            }
        }
        ui.id("over").label(format!("over {over:?}"));
    };
    stage.frame(&mut page);
    for (path, text) in [("a1", "over [\"a1\"]"), ("b1", "over [\"b1\"]"), ("over", "over []")] {
        stage.point(path);
        stage.frame(&mut page);
        assert_eq!(stage.text("over"), text);
    }
    // It is used like a button, and draws nothing over the picture of the game but the focus.
    stage.key(Key::Tab);
    stage.frame(&mut page);
    assert_eq!(stage.focus(), "a1");
}

#[test]
fn only_what_the_interface_uses_is_kept_from_the_game() {
    let mut stage = stage();
    let mut hud = |ui: &mut Ui| {
        ui.hud(|ui| {
            ui.anchor(Anchor::TopLeft).panel(|ui| ui.label("Score"));
            let _ = ui.anchor(Anchor::TopRight).button("Menu");
        });
    };
    stage.frame(&mut hud);
    // The world is there for the game, a panel and a button are not.
    let world = stage.at(640., 500.);
    stage.ui.input(world);
    assert!(!stage.ui.wants_pointer() && !stage.left(true) && !stage.left(false));
    stage.point("score");
    assert!(stage.ui.wants_pointer() && stage.left(true));
    // The release belongs to the press, wherever it happens. And the other way around.
    let world = stage.at(640., 500.);
    stage.ui.input(world.clone());
    assert!(stage.left(false));
    assert!(!stage.left(true));
    stage.point("menu");
    assert!(!stage.left(false));
    // A HUD never takes keys or the gamepad.
    assert!(!stage.key(Key::Space) && !stage.key(Key::Down) && !stage.pad(Pad::A) && !stage.ui.wants_keys());
    assert_eq!(stage.focus(), "");
    // A page does, but not those that it has no use for.
    let mut page = |ui: &mut Ui| {
        let _ = ui.button("Play");
    };
    stage.frame(&mut page);
    assert!(stage.key(Key::Enter) && stage.pad(Pad::A));
    assert!(!stage.key(Key::F(5)) && !stage.key(Key::Char('w')) && !stage.key(Key::Escape));
}

#[test]
fn the_focus_moves_in_space_wraps_and_skips_what_is_disabled() {
    let mut stage = stage();
    let mut page = |ui: &mut Ui| {
        ui.id("menu").column(|ui| {
            for name in ["One", "Two", "Three"] {
                let _ = ui.disabled(name == "Two").button(name);
            }
            ui.row(|ui| {
                let _ = ui.button("Left");
                let _ = ui.button("Right");
            });
        });
    };
    stage.frame(&mut page);
    assert_eq!(stage.focus(), "menu/one");
    // The first press of a key after the start shows where the focus is.
    for (pad, focus) in [
        (Pad::Down, "menu/three"),
        (Pad::Down, "menu/left"),
        (Pad::Right, "menu/right"),
        (Pad::Right, "menu/left"),
        (Pad::Down, "menu/one"),
        (Pad::Up, "menu/left"),
        (Pad::Up, "menu/three"),
    ] {
        stage.pad(pad);
        stage.frame(&mut page);
        assert_eq!(stage.focus(), focus, "after {pad:?}");
    }
    stage.key(Key::Tab);
    stage.frame(&mut page);
    assert_eq!(stage.focus(), "menu/left");
    stage.ui.input(Event::chord(Key::Tab, Mods { shift: true, ..Mods::default() }));
    stage.frame(&mut page);
    assert_eq!(stage.focus(), "menu/three");
    assert_eq!(stage.ui.device(), Device::Keyboard);
}

#[test]
fn a_held_direction_repeats_but_stops_at_the_end() {
    let mut stage = stage();
    let mut page = |ui: &mut Ui| {
        for i in 0..8 {
            let _ = ui.button(format!("B{i}"));
        }
    };
    stage.frame(&mut page);
    stage.ui.input(Event::Stick(Vec2::new(0.1, 0.9)));
    stage.frame(&mut page);
    assert_eq!(stage.focus(), "b1");
    stage.wait(3., &mut page);
    assert_eq!(stage.focus(), "b7");
    stage.ui.input(Event::Stick(Vec2::ZERO));
    stage.wait(1., &mut page);
    assert_eq!(stage.focus(), "b7");
}

#[test]
fn a_dialog_takes_the_focus_and_gives_it_back() {
    let mut stage = stage();
    let (mut open, mut below) = (false, 0);
    let mut page = |ui: &mut Ui| {
        let _ = ui.button("First");
        if ui.button("Leave").clicked() {
            open = true;
        }
        if ui.button("Below").clicked() {
            below += 1;
        }
        ui.modal("Sure?", &mut open, |ui| {
            let _ = ui.button("Yes");
            if ui.autofocus().button("No").clicked() {
                ui.close();
            }
        });
        ui.id("state").label(format!("{below}"));
    };
    stage.frame(&mut page);
    let below = stage.center("below");
    stage.key(Key::Down);
    stage.key(Key::Enter);
    stage.frame(&mut page);
    assert_eq!(stage.focus(), "sure/no");
    // Nothing of the page can be reached, not even with Tab.
    stage.key(Key::Tab);
    stage.frame(&mut page);
    assert_eq!(stage.focus(), "sure/yes");
    stage.ui.input(Event::Pointer(below));
    assert!(stage.left(true) && stage.left(false));
    stage.frame(&mut page);
    assert_eq!(stage.text("state"), "0");
    stage.pad(Pad::B);
    stage.frame(&mut page);
    assert_eq!(stage.focus(), "leave");
    assert!(stage.ui.get("sure").is_err());
    // Closed from inside it is the same.
    stage.pad(Pad::A);
    stage.frame(&mut page);
    stage.pad(Pad::A);
    stage.frame(&mut page);
    assert_eq!((stage.focus().as_str(), stage.ui.get("sure").is_err()), ("leave", true));
}

#[test]
fn the_focus_goes_to_the_nearest_when_its_widget_disappears() {
    let mut stage = stage();
    let mut items = vec!["a", "b", "c", "d"];
    let page = |ui: &mut Ui, items: &mut Vec<&str>| {
        let mut gone = None;
        for (i, item) in items.iter().enumerate() {
            if ui.button(item).clicked() {
                gone = Some(i);
            }
        }
        if let Some(i) = gone {
            items.remove(i);
        }
    };
    stage.frame(|ui| page(ui, &mut items));
    stage.key(Key::Down);
    stage.key(Key::Enter);
    stage.frame(|ui| page(ui, &mut items));
    stage.frame(|ui| page(ui, &mut items));
    assert_eq!(items, ["a", "c", "d"]);
    assert_eq!(stage.focus(), "c");
}

#[test]
fn sliders_follow_the_pointer_and_step_with_keys() {
    let mut stage = stage();
    let (mut volume, mut size) = (0.5_f32, 3_u8);
    let mut page = |ui: &mut Ui| {
        ui.width(500).panel(|ui| {
            ui.slider("Volume", &mut volume, 0.0..=1.0);
            ui.step(2).slider("Size", &mut size, 1..=9);
        });
        ui.id("now").label(format!("{volume:.2} {size}"));
    };
    stage.frame(&mut page);
    stage.key(Key::Right);
    stage.key(Key::Right);
    stage.key(Key::Left);
    stage.key(Key::Down);
    stage.pad(Pad::Right);
    stage.frame(&mut page);
    assert_eq!(stage.text("now"), "0.55 5");
    // The pointer can leave the track while it holds it.
    let row = stage.ui.get("volume").unwrap().rect;
    let y = row.get_center().y();
    for (x, down) in [(row.end().x() - 170., Some(true)), (row.end().x() + 400., None)] {
        let to = stage.at(x, y + if down.is_some() { 0. } else { 200. });
        stage.ui.input(to);
        if let Some(down) = down {
            stage.left(down);
        }
        stage.frame(&mut page);
    }
    assert_eq!(stage.text("now"), "1.00 5");
    stage.left(false);
    let back = stage.at(row.position.x(), y);
    stage.ui.input(back);
    stage.frame(&mut page);
    assert_eq!(stage.text("now"), "1.00 5");
}

#[test]
fn text_is_edited_with_clipboard_undo_and_input_method() {
    let mut stage = stage();
    let mut name = "Ada".to_owned();
    let page = |ui: &mut Ui, name: &mut String| {
        ui.width(400).panel(|ui| {
            ui.text_field("Name", name);
            let _ = ui.button("Ok");
        });
    };
    let mut frame = |stage: &mut Stage| {
        stage.frame(|ui| page(ui, &mut name));
        name.clone()
    };
    frame(&mut stage);
    stage.ui.input(Event::Text(" Löwe".into()));
    assert_eq!(frame(&mut stage), "Ada Löwe");
    // Letters belong to the field, also as keys. The game must not walk while somebody writes.
    assert!(stage.key(Key::Char('w')) && stage.ui.wants_keys());
    stage.key(Key::Backspace);
    stage.ui.input(Event::Text("a👨‍👩‍👧".into()));
    stage.key(Key::Backspace);
    assert_eq!(frame(&mut stage), "Ada Löwa");
    stage.command('A');
    stage.command('c');
    frame(&mut stage);
    assert_eq!(stage.ui.take_clipboard().as_deref(), Some("Ada Löwa"));
    assert_eq!(stage.ui.take_clipboard(), None);
    stage.ui.input(Event::Paste("two\nlines".into()));
    assert_eq!(frame(&mut stage), "two lines");
    stage.command('z');
    assert_eq!(frame(&mut stage), "Ada Löwa");
    // What the input method has not finished is not in the text yet.
    stage.key(Key::End);
    stage.ui.input(Event::Compose("にほ".into()));
    assert_eq!(frame(&mut stage), "Ada Löwa");
    let caret = stage.ui.caret().expect("a field is edited");
    assert!(stage.ui.get("name").unwrap().rect.has_point(caret.position));
    stage.ui.input(Event::Text("日本".into()));
    assert_eq!(frame(&mut stage), "Ada Löwa日本");
    // Down leaves a field with one line.
    stage.key(Key::Down);
    frame(&mut stage);
    assert_eq!((stage.focus().as_str(), stage.ui.caret()), ("ok", None));
}

#[test]
fn the_space_that_opens_a_field_is_not_written_into_it() {
    let mut stage = stage();
    let (mut open, mut name) = (false, "Ada".to_owned());
    let mut page = |ui: &mut Ui| {
        open |= ui.button("Rename").clicked();
        ui.modal("Name", &mut open, |ui| ui.autofocus().text_field("New", &mut name).changed());
    };
    stage.frame(&mut page);
    stage.key(Key::Space);
    stage.ui.input(Event::Text(" ".into()));
    stage.key(Key::Char('l'));
    stage.ui.input(Event::Text("l".into()));
    stage.key(Key::Space);
    stage.ui.input(Event::Text(" ".into()));
    stage.frame(&mut page);
    assert_eq!(stage.ui.get("name/new").unwrap().value, "Adal ");
}

#[test]
fn a_release_outside_of_the_window_ends_the_press() {
    let mut stage = stage();
    let mut volume = 0.5;
    let mut page = |ui: &mut Ui| {
        ui.width(400).slider("Volume", &mut volume, 0.0..=1.0);
    };
    stage.frame(&mut page);
    stage.point("volume");
    stage.left(true);
    stage.ui.input(Event::PointerLeft);
    assert!(stage.left(false));
    stage.frame(&mut page);
    let before = stage.ui.get("volume").unwrap();
    assert!(!before.is(State::Pressed));
    let back = stage.at(60., 40.);
    stage.ui.input(back);
    stage.frame(&mut page);
    assert_eq!(stage.ui.get("volume").unwrap().value, before.value);
}

#[test]
fn the_pointer_places_the_cursor_and_selects() {
    let mut stage = stage();
    let mut text = "one two three".to_owned();
    let page = |ui: &mut Ui, text: &mut String| {
        ui.width(400).text_field("", text);
    };
    stage.frame(|ui| page(ui, &mut text));
    let rect = stage.ui.get("text-field").unwrap().rect;
    // Before the first letter, then beyond the last one.
    for (x, down) in [(2., true), (rect.size.x() - 4., false)] {
        let at = stage.at(rect.position.x() + x, rect.get_center().y());
        stage.ui.input(at);
        stage.left(down);
        stage.frame(|ui| page(ui, &mut text));
    }
    stage.ui.input(Event::Text("x".into()));
    stage.frame(|ui| page(ui, &mut text));
    assert_eq!(text, "x");
}

#[test]
fn numbers_and_bindings_take_only_what_fits() {
    let mut stage = stage();
    let (mut lives, mut jump) = (3_u32, Binding::Key(Key::Space));
    let mut page = |ui: &mut Ui| {
        ui.width(500).panel(|ui| {
            ui.number("Lives", &mut lives, 1..=20);
            ui.binding("Jump", &mut jump);
        });
        ui.id("now").label(format!("{lives} {jump}"));
    };
    stage.frame(&mut page);
    stage.command('a');
    stage.ui.input(Event::Text("9x".into()));
    stage.ui.input(Event::Text("99".into()));
    stage.frame(&mut page);
    // It counts when it is complete.
    assert_eq!(stage.text("now"), "3 Space");
    stage.key(Key::Down);
    stage.frame(&mut page);
    stage.frame(&mut page);
    assert_eq!(stage.text("now"), "20 Space");
    stage.key(Key::Enter);
    stage.frame(&mut page);
    assert!(stage.ui.get("jump").unwrap().is(State::Listening));
    assert!(stage.ui.input(Event::Pad { button: Pad::Y, down: true }));
    stage.frame(&mut page);
    assert_eq!(stage.text("now"), "20 Y");
    // Escape leaves it as it was.
    stage.key(Key::Enter);
    stage.key(Key::Escape);
    stage.frame(&mut page);
    assert_eq!(stage.text("now"), "20 Y");
}

#[test]
fn menus_and_tabs_work_without_a_pointer() {
    let mut stage = stage();
    let (mut quality, mut tab) = (0, 0);
    let mut page = |ui: &mut Ui| {
        let open = ui.tabs("pages", &mut tab, &["Video", "Audio"]);
        ui.dropdown("Quality", &mut quality, &["Low", "Medium", "High"]);
        ui.id("now").label(format!("{open} {quality}"));
    };
    stage.frame(&mut page);
    stage.pad(Pad::Down);
    stage.pad(Pad::A);
    stage.frame(&mut page);
    assert_eq!(stage.focus(), "quality/low");
    stage.pad(Pad::Down);
    stage.pad(Pad::Down);
    stage.pad(Pad::A);
    stage.frame(&mut page);
    assert_eq!((stage.text("now").as_str(), stage.focus().as_str()), ("0 2", "quality"));
    stage.pad(Pad::Left);
    stage.pad(Pad::RightShoulder);
    stage.frame(&mut page);
    assert_eq!(stage.text("now"), "1 1");
    stage.ui.input(Event::chord(Key::Tab, Mods { command: true, ..Mods::default() }));
    stage.pad(Pad::A);
    stage.pad(Pad::B);
    stage.frame(&mut page);
    assert_eq!((stage.text("now").as_str(), stage.focus().as_str()), ("0 1", "quality"));
}

#[test]
fn things_are_dragged_with_the_pointer_and_with_the_gamepad() {
    let mut stage = stage();
    let mut slots = [Some(Icon::Sword), None, Some(Icon::Key), None];
    let page = |ui: &mut Ui, slots: &mut [Option<Icon>; 4]| {
        ui.id("bag").row(|ui| {
            for i in 0..4 {
                let slot = ui.slot(i as u64, |ui| {
                    if let Some(icon) = slots[i] {
                        ui.icon(icon);
                    }
                });
                if let Some(from) = slot.dropped() {
                    slots.swap(from as usize, i);
                }
            }
        });
    };
    stage.frame(|ui| page(ui, &mut slots));
    stage.point("bag/slot-0");
    stage.left(true);
    stage.point("bag/slot-1");
    stage.frame(|ui| page(ui, &mut slots));
    assert!(stage.ui.get("bag/slot-0").unwrap().is(State::Dragged));
    assert_eq!(stage.ui.cursor(), Cursor::Grab);
    stage.left(false);
    stage.frame(|ui| page(ui, &mut slots));
    assert_eq!(slots, [None, Some(Icon::Sword), Some(Icon::Key), None]);
    // Dropped beside everything it stays where it was.
    stage.point("bag/slot-1");
    stage.left(true);
    let away = stage.at(900., 600.);
    stage.ui.input(away);
    stage.left(false);
    stage.frame(|ui| page(ui, &mut slots));
    assert_eq!(slots[1], Some(Icon::Sword));
    // A picks it up, A puts it down, B puts it back.
    stage.ui.act("bag/slot-1", Act::Focus).unwrap();
    for button in [Pad::A, Pad::Right, Pad::Right, Pad::A, Pad::A, Pad::Left, Pad::B] {
        stage.pad(button);
        stage.frame(|ui| page(ui, &mut slots));
    }
    assert_eq!(slots, [None, None, Some(Icon::Key), Some(Icon::Sword)]);
    // An empty slot has nothing to drag.
    stage.ui.act("bag/slot-2", Act::DragTo("bag/slot-0".into())).unwrap();
    stage.frame(|ui| page(ui, &mut slots));
    assert_eq!(slots[0], Some(Icon::Key));
    let why = refused(stage.ui.act("bag/slot-1", Act::DragTo("bag/slot-0".into())));
    assert!(why.contains("cannot be dragged"), "{why}");
}

#[test]
fn double_clicks_long_presses_and_held_buttons_need_their_time() {
    let mut stage = stage();
    let mut log = Vec::new();
    let page = |ui: &mut Ui, log: &mut Vec<&str>| {
        let open = ui.button("Open");
        for (what, yes) in [("click", open.clicked()), ("double", open.double_clicked()), ("long", open.long_pressed())]
        {
            if yes {
                log.push(what);
            }
        }
        if ui.hold(1).button("Delete").clicked() {
            log.push("deleted");
        }
    };
    stage.frame(|ui| page(ui, &mut log));
    stage.click("open");
    stage.click("open");
    stage.frame(|ui| page(ui, &mut log));
    assert_eq!(log, ["click", "click", "double"]);
    log.clear();
    stage.click("delete");
    stage.wait(2., |ui| page(ui, &mut log));
    assert!(log.is_empty());
    stage.left(true);
    stage.wait(0.8, |ui| page(ui, &mut log));
    assert!(log.is_empty());
    stage.wait(1., |ui| page(ui, &mut log));
    assert_eq!(log, ["deleted"]);
    stage.left(false);
    log.clear();
    stage.point("open");
    stage.left(true);
    stage.wait(0.7, |ui| page(ui, &mut log));
    stage.left(false);
    stage.wait(0.1, |ui| page(ui, &mut log));
    assert_eq!(log, ["long"]);
    // Nothing stays pressed when the window loses the focus.
    log.clear();
    stage.ui.act("delete", Act::Focus).unwrap();
    stage.ui.input(Event::Pad { button: Pad::A, down: true });
    stage.wait(0.5, |ui| page(ui, &mut log));
    stage.ui.input(Event::Blur);
    stage.wait(2., |ui| page(ui, &mut log));
    assert!(log.is_empty());
}

#[test]
fn a_long_list_describes_only_what_is_visible() {
    let mut stage = stage();
    let mut described = Vec::new();
    let mut bought = None;
    let page = |ui: &mut Ui, described: &mut Vec<usize>, bought: &mut Option<usize>| {
        described.clear();
        ui.height(300).width(400).row_height(40).list("items", 10_000, |ui, row| {
            described.push(row);
            if ui.button(format!("Buy {row}")).clicked() {
                *bought = Some(row);
            }
        });
    };
    let mut frame = |stage: &mut Stage| {
        stage.frame(|ui| page(ui, &mut described, &mut bought));
        assert!(described.len() < 20, "{} rows", described.len());
        (described.clone(), bought.take())
    };
    frame(&mut stage);
    stage.key(Key::End);
    frame(&mut stage);
    assert_eq!(stage.focus(), "items/9999/buy-9999");
    let last = stage.ui.get("items/9999/buy-9999").unwrap();
    assert!(!last.is(State::Clipped) && !last.is(State::Hidden), "{last}");
    stage.key(Key::PageUp);
    frame(&mut stage);
    assert_eq!(stage.focus(), "items/9992/buy-9992");
    // The wheel can move away from the focus, which is still there afterwards.
    stage.point("items");
    for _ in 0..200 {
        stage.ui.input(Event::Wheel(Vec2::new(0., 3.)));
    }
    for _ in 0..60 {
        frame(&mut stage);
    }
    let (rows, _) = frame(&mut stage);
    assert!(rows[0] < 9900 && rows.contains(&9992), "{rows:?}");
    // Nobody can see where it is, so the first key only shows it.
    stage.key(Key::Enter);
    assert_eq!(frame(&mut stage).1, None);
    stage.key(Key::Enter);
    assert_eq!(frame(&mut stage).1, Some(9992));
    // An agent reaches every row without scrolling.
    stage.ui.act("items/5000/buy-5000", Act::Click).unwrap();
    assert_eq!(frame(&mut stage).1, Some(5000));
    stage.ui.act("items/12/sell", Act::Click).unwrap();
    frame(&mut stage);
    let refused = stage.ui.take_refused();
    assert_eq!(refused.len(), 1);
    assert!(refused[0].cause.contains("items/12/sell"), "{}", refused[0].cause);
    let why = common::refused(stage.ui.act("items/10000", Act::Click));
    assert!(why.contains("no row 10000") && why.contains("0 to 9999"), "{why}");
}

#[test]
fn a_scroll_area_shows_what_gets_the_focus() {
    let mut stage = Stage::new(1280, 720);
    let mut page = |ui: &mut Ui| {
        ui.width(300).height(200).scroll(|ui| {
            for i in 0..20 {
                let _ = ui.button(format!("B{i}"));
            }
        });
        let _ = ui.button("Below");
    };
    stage.frame(&mut page);
    assert!(stage.ui.get("b9").unwrap().is(State::Hidden));
    for _ in 0..9 {
        stage.key(Key::Down);
        stage.frame(&mut page);
    }
    stage.wait(0.5, &mut page);
    let b9 = stage.ui.get("b9").unwrap();
    assert!(b9.is(State::Focused) && !b9.is(State::Clipped), "{b9}");
    // The right stick scrolls without the focus.
    stage.ui.input(Event::RightStick(Vec2::new(0., 1.)));
    stage.wait(1., &mut page);
    assert!(!stage.ui.get("b19").unwrap().is(State::Clipped));
    assert_eq!(stage.focus(), "b9");
}

#[test]
fn explanations_and_messages_come_and_go_with_the_time() {
    let mut stage = stage();
    let mut saves = 0;
    let mut page = |ui: &mut Ui| {
        if ui.tip("Writes the game to the disk").button("Save").clicked() {
            saves += 1;
            ui.color(Tone::Good).toast("Saved");
        }
    };
    stage.frame(&mut page);
    stage.point("save");
    stage.frame(&mut page);
    let shown = |stage: &Stage, what: &str| stage.ui.tree().0.iter().any(|widget| widget.text.contains(what));
    assert!(!shown(&stage, "disk"));
    stage.wait(0.6, &mut page);
    assert!(shown(&stage, "disk"));
    stage.click("save");
    stage.frame(&mut page);
    assert!(shown(&stage, "Saved") && !shown(&stage, "disk"));
    stage.wait(4., &mut page);
    assert!(!shown(&stage, "Saved"));
}

#[test]
fn a_context_menu_opens_with_every_device() {
    let mut stage = stage();
    let mut done = 0;
    let mut page = |ui: &mut Ui| {
        let item = ui.button("Apple");
        ui.context_menu(&item, |ui| {
            if ui.menu_item("Eat").clicked() {
                done += 1;
            }
        });
        ui.id("done").label(format!("{done}"));
    };
    stage.frame(&mut page);
    stage.ui.act("apple", Act::RightClick).unwrap();
    stage.frame(&mut page);
    stage.click("apple/eat");
    stage.frame(&mut page);
    assert_eq!(stage.text("done"), "1");
    assert!(stage.ui.get("apple/eat").is_err());
    stage.pad(Pad::X);
    stage.frame(&mut page);
    assert_eq!(stage.focus(), "apple/eat");
    stage.pad(Pad::A);
    stage.frame(&mut page);
    assert_eq!((stage.text("done").as_str(), stage.focus().as_str()), ("2", "apple"));
    // A long press, and a click beside it closes it without doing anything.
    stage.point("apple");
    stage.left(true);
    stage.wait(0.7, &mut page);
    stage.left(false);
    assert!(stage.ui.get("apple/eat").is_ok());
    let away = stage.at(900., 600.);
    stage.ui.input(away);
    assert!(stage.left(true));
    stage.left(false);
    stage.frame(&mut page);
    assert!(stage.ui.get("apple/eat").is_err());
    assert_eq!(stage.text("done"), "2");
}

#[test]
fn a_radial_menu_follows_stick_and_pointer() {
    let mut stage = stage();
    let (mut chosen, mut taken) = (0, None);
    let mut page = |ui: &mut Ui| {
        if ui.radial("wheel", &mut chosen, &["Up", "Right", "Down", "Left"]).clicked() {
            taken = Some(chosen);
        }
        ui.id("now").label(format!("{chosen} {taken:?}"));
    };
    stage.frame(&mut page);
    stage.ui.input(Event::Stick(Vec2::new(1., 0.)));
    stage.frame(&mut page);
    stage.pad(Pad::A);
    stage.frame(&mut page);
    assert_eq!(stage.text("now"), "1 Some(1)");
    stage.ui.input(Event::Stick(Vec2::ZERO));
    let middle = stage.center("wheel");
    stage.ui.input(Event::Pointer(middle + Vec2::new(-100., 5.)));
    stage.left(true);
    stage.left(false);
    stage.frame(&mut page);
    assert_eq!(stage.text("now"), "3 Some(3)");
    stage.key(Key::Right);
    stage.frame(&mut page);
    assert_eq!(stage.text("now"), "0 Some(3)");
}

#[test]
fn a_table_sorts_and_a_tree_unfolds() {
    let mut stage = stage();
    let mut game = Game::at(Page::Journal);
    stage.frame(|ui| game.describe(ui));
    stage.click("journal/things/price");
    stage.frame(|ui| game.describe(ui));
    assert_eq!(game.sort, (2, true));
    stage.click("journal/things/rows/4");
    stage.frame(|ui| game.describe(ui));
    assert_eq!(game.row, Some(4));
    let cellar = "journal/places/woods/mill/cellar";
    assert!(stage.ui.get(cellar).is_ok());
    stage.ui.act("journal/places/woods/mill", Act::Focus).unwrap();
    stage.key(Key::Left);
    stage.frame(|ui| game.describe(ui));
    assert!(stage.ui.get(cellar).is_err());
    stage.key(Key::Right);
    stage.frame(|ui| game.describe(ui));
    assert!(stage.ui.get(cellar).is_ok());
}

/// Whoever hears that something goes down also hears the rest of it, whatever opens or closes in between.
#[test]
fn a_page_that_opens_leaves_the_game_what_it_holds() {
    let mut stage = stage();
    let page = |ui: &mut Ui, open: bool| {
        if open {
            let _ = ui.button("Play");
        }
    };
    let repeat = |key| Event::Key { key, down: true, repeat: true, mods: Mods::default() };
    stage.frame(|ui| page(ui, false));
    assert!(!stage.ui.input(Event::key(Key::Right)) && !stage.ui.input(Event::Stick(Vec2::new(0., 1.))));
    stage.frame(|ui| page(ui, true));
    assert!(!stage.ui.input(repeat(Key::Right)) && !stage.ui.input(Event::key_up(Key::Right)));
    // The stick has no press. The game must not go on with the last place that it has heard of.
    assert!(stage.ui.input(Event::Stick(Vec2::new(0., 0.9))) && !stage.ui.input(Event::Stick(Vec2::ZERO)));
    assert!(stage.ui.input(Event::key(Key::Enter)));
    stage.frame(|ui| page(ui, false));
    assert!(stage.ui.input(repeat(Key::Enter)) && stage.ui.input(Event::key_up(Key::Enter)));
}

#[test]
fn what_a_player_holds_ends_with_its_widget() {
    let mut stage = stage();
    let (mut volume, mut lost, mut resets, mut jump) = (0.5_f32, false, 0, Binding::None);
    let mut page = |ui: &mut Ui, lost: &mut bool| {
        ui.width(400).slider("Volume", &mut volume, 0.0..=1.0);
        if ui.hold(0.5).button("Reset").clicked() {
            resets += 1;
        }
        ui.binding("Jump", &mut jump);
        let _ = ui.slot(1, |ui| ui.label("x"));
        ui.modal("Lost", lost, |ui| ui.button("Ok").clicked());
        (volume, resets)
    };
    let mut told = (0., 0);
    // A button that has to be held, when the focus leaves it.
    stage.frame(|ui| told = page(ui, &mut lost));
    stage.ui.act("reset", Act::Focus).unwrap();
    stage.ui.input(Event::key(Key::Enter));
    stage.frame(|ui| told = page(ui, &mut lost));
    stage.key(Key::Up);
    stage.wait(1., |ui| told = page(ui, &mut lost));
    assert_eq!(told.1, 0);
    // A slider, when a dialog opens over it.
    stage.point("volume");
    stage.left(true);
    stage.frame(|ui| told = page(ui, &mut lost));
    lost = true;
    stage.frame(|ui| told = page(ui, &mut lost));
    let (before, away) = (told.0, stage.at(20., 20.));
    stage.ui.input(away);
    stage.frame(|ui| told = page(ui, &mut lost));
    assert_eq!((told.0, stage.left(false)), (before, true));
    lost = false;
    stage.frame(|ui| told = page(ui, &mut lost));
    // What was picked up, and a field that waits for a key, when the page is gone.
    let mut hud = |ui: &mut Ui| ui.hud(|ui| ui.label("Score"));
    for (path, cursor) in [("slot-1", Cursor::Grab), ("jump", Cursor::Hand)] {
        stage.ui.act(path, Act::Focus).unwrap();
        stage.pad(Pad::A);
        stage.frame(|ui| told = page(ui, &mut lost));
        stage.point(path);
        stage.frame(|ui| told = page(ui, &mut lost));
        assert_eq!(stage.ui.cursor(), cursor);
        stage.frame(&mut hud);
        assert!(stage.ui.cursor() == Cursor::Arrow && !stage.pad(Pad::A) && !stage.key(Key::Char('w')), "{path}");
        stage.frame(|ui| told = page(ui, &mut lost));
    }
}

#[test]
fn a_dialog_that_opens_later_lies_above_wherever_it_is_described() {
    let mut stage = stage();
    let (mut sure, mut options, mut deleted) = (false, true, false);
    let mut page = |ui: &mut Ui| {
        ui.modal("Sure", &mut sure, |ui| {
            if ui.button("Yes").clicked() {
                deleted = true;
                ui.close();
            }
        });
        ui.modal("Options", &mut options, |ui| sure |= ui.button("Delete").clicked());
        ui.id("deleted").label(format!("{deleted}"));
    };
    stage.frame(&mut page);
    stage.key(Key::Enter);
    stage.wait(0.1, &mut page);
    assert_eq!(stage.focus(), "sure/yes");
    stage.click("sure/yes");
    stage.frame(&mut page);
    assert_eq!((stage.text("deleted").as_str(), stage.focus().as_str()), ("true", "options/delete"));
}

#[test]
fn the_pointer_stays_where_it_is_when_the_window_grows() {
    let mut stage = stage();
    let mut page = |ui: &mut Ui| _ = ui.anchor(Anchor::Center).button("Middle");
    stage.frame(&mut page);
    stage.point("middle");
    stage.frame(&mut page);
    assert!(stage.ui.get("middle").unwrap().is(State::Hovered));
    stage.screen = Screen::new(2560, 1440, stage.screen.time);
    stage.frame(&mut page);
    assert!(!stage.ui.get("middle").unwrap().is(State::Hovered) && !stage.left(true));
}
