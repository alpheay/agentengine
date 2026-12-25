//! What an agent reads and does, and what it is told is wrong.
mod common;
use agentengine_core::{Color, Vec2};
use agentengine_reflect::{Reflect, Value, json, parse};
use agentengine_ui::*;
use common::*;

fn kinds(stage: &Stage) -> Vec<(ProblemKind, String)> {
    stage.ui.problems().into_iter().map(|problem| (problem.kind, problem.path)).collect()
}

#[test]
fn the_tree_names_every_widget() {
    let mut stage = stage();
    let (mut volume, mut subtitles, mut quality, mut name) = (0.8, true, 1, "Ada".to_owned());
    stage.frame(|ui| {
        ui.id("menu").width(420).panel(|ui| {
            ui.heading("Settings");
            ui.scope("audio", |ui| {
                ui.slider("Volume", &mut volume, 0.0..=1.0);
                ui.toggle("Subtitles", &mut subtitles);
            });
            ui.dropdown("Quality", &mut quality, &["Low", "High"]);
            ui.text_field("Name", &mut name);
            let _ = ui.disabled(true).button("Apply");
            ui.label("Score: 120");
            ui.label("Score: 7");
        });
    });
    let tree = stage.ui.tree().to_string();
    let lines: Vec<&str> = tree.lines().map(|line| line.split(" @").next().unwrap_or_default()).collect();
    assert_eq!(
        lines,
        [
            "menu panel",
            "  settings label \"Settings\"",
            "  audio group",
            "    volume slider \"Volume\" = 0.8 focused",
            "    subtitles toggle \"Subtitles\" = true",
            "  quality dropdown \"Quality\" = \"High\"",
            "  name text-field \"Name\" = \"Ada\"",
            "  apply button \"Apply\" disabled",
            "  score label \"Score: 120\"",
            "  score-2 label \"Score: 7\"",
        ],
        "{tree}"
    );
    let value = stage.ui.tree().to_value();
    assert_eq!(value[3]["path"], json!("menu/audio/volume"));
    assert_eq!(value[3]["state"], json!(["focused"]));
    assert_eq!(parse::<Tree>(&value).unwrap(), stage.ui.tree());
    assert_eq!(kinds(&stage), []);
}

#[test]
fn a_control_keeps_its_path_beside_a_text_that_says_the_same() {
    let mut stage = stage();
    stage.frame(|ui| {
        ui.icon(Icon::Save);
        ui.label("Save");
        ui.label("Save 2");
        let _ = ui.button("Save");
        let _ = ui.button("Save 2");
    });
    let tree = stage.ui.tree();
    let paths: Vec<(&str, Role)> = tree.0.iter().map(|widget| (widget.path.as_str(), widget.role)).collect();
    assert_eq!(
        paths,
        [
            ("save-3", Role::Image),
            ("save-4", Role::Label),
            ("save-5", Role::Label),
            ("save", Role::Button),
            ("save-2", Role::Button)
        ]
    );
}

#[test]
fn acts_do_what_a_player_would_and_explain_a_refusal() {
    let mut stage = stage();
    let mut game = Game::at(Page::Menu);
    stage.frame(|ui| game.describe(ui));
    let mut play = |stage: &mut Stage, path: &str, act: Act| -> agentengine_core::Result<()> {
        stage.ui.act(path, act)?;
        stage.frame(|ui| game.describe(ui));
        Ok(())
    };
    let why = refused(play(&mut stage, "menu/setings", Act::Click));
    assert!(why.contains("no widget `menu/setings`") && why.contains("settings"), "{why}");
    let why = refused(play(&mut stage, "menu/load-game", Act::Click));
    assert!(why.contains("`menu/load-game` is disabled"), "{why}");
    let why = refused(play(&mut stage, "menu/emberwood", Act::Click));
    assert!(why.contains("only shows something: it is a label"), "{why}");
    play(&mut stage, "menu/quit", Act::Click).unwrap();
    let why = refused(play(&mut stage, "menu/continue", Act::Click));
    assert!(why.contains("is covered by the dialog `quit-the-game`"), "{why}");
    play(&mut stage, "quit-the-game/stay", Act::Click).unwrap();
    // The path can also be written like the labels, and without its start.
    play(&mut stage, "Settings", Act::Click).unwrap();
    play(&mut stage, "settings/pages", Act::Set(json!("audio"))).unwrap();
    play(&mut stage, "music", Act::Set(json!(0.25))).unwrap();
    let why = refused(play(&mut stage, "music", Act::Set(json!(3))));
    assert!(why.contains("a number from 0 to 1"), "{why}");
    let why = refused(play(&mut stage, "voices", Act::Set(json!("maybe"))));
    assert!(why.contains("true or false"), "{why}");
    play(&mut stage, "settings/pages/player", Act::Click).unwrap();
    play(&mut stage, "name", Act::Type(" of Emberwood".into())).unwrap();
    play(&mut stage, "lives", Act::Set(json!(7))).unwrap();
    play(&mut stage, "settings/pages/video", Act::Click).unwrap();
    play(&mut stage, "quality", Act::Set(json!("ultra"))).unwrap();
    let why = refused(play(&mut stage, "quality", Act::Set(json!("Hihg"))));
    assert!(why.contains("High"), "{why}");
    let why = refused(play(&mut stage, "quality", Act::Type("High".into())));
    assert!(why.contains("nothing can be written"), "{why}");
    assert_eq!((game.music, game.quality, game.lives, game.name.as_str()), (0.25, 3, 7, "Rowan of Emberwood"));
}

#[test]
fn an_act_scrolls_to_its_widget_first() {
    let mut stage = Stage::new(1280, 400);
    let mut clicked = 0;
    let mut page = |ui: &mut Ui| {
        ui.height(200).scroll(|ui| {
            for i in 0..30 {
                if ui.button(format!("B{i}")).clicked() {
                    clicked = i;
                }
            }
        });
        ui.id("now").label(format!("{clicked}"));
    };
    stage.frame(&mut page);
    stage.ui.act("b25", Act::Click).unwrap();
    stage.frame(&mut page);
    assert_eq!(stage.text("now"), "25");
    let before = stage.ui.get("b25").unwrap().rect;
    stage.ui.act("scroll", Act::Scroll(-3.)).unwrap();
    stage.wait(0.5, &mut page);
    assert!(stage.ui.get("b25").unwrap().rect.position.y() > before.position.y() + 50.);
}

#[test]
fn a_list_of_texts_scrolls_unless_something_is_in_the_way() {
    let mut stage = stage();
    let mut sure = false;
    let page = |ui: &mut Ui, sure: &mut bool| {
        ui.height(200).list("lines", 1000, |ui, row| ui.label(format!("line {row}")));
        ui.id("alone").label("One");
        ui.modal("Sure", sure, |ui| ui.button("Yes").clicked());
    };
    stage.frame(|ui| page(ui, &mut sure));
    stage.point("lines");
    assert!(stage.ui.input(Event::Wheel(Vec2::new(0., -3.))), "the game does not get it too");
    stage.wait(0.5, |ui| page(ui, &mut sure));
    assert!(stage.ui.get("lines/0").is_err() && stage.ui.get("lines/5").is_ok());
    // The bar at its right edge.
    let (list, before) = (stage.ui.get("lines").unwrap().rect, stage.ui.tree().to_string());
    let bar = |y: f32| Vec2::new(list.end().x - 3., list.position.y + y);
    stage.ui.input(Event::Pointer(bar(2.)));
    assert!(stage.left(true));
    stage.ui.input(Event::Pointer(bar(100.)));
    stage.left(false);
    stage.wait(0.5, |ui| page(ui, &mut sure));
    assert_ne!(stage.ui.tree().to_string(), before);
    let refusal = stage.ui.act("alone", Act::Scroll(3.)).unwrap_err();
    assert_eq!(refusal.cause, "there is nothing to scroll in `alone`");
    sure = true;
    stage.frame(|ui| page(ui, &mut sure));
    let refusal = stage.ui.act("lines", Act::Scroll(3.)).unwrap_err();
    assert_eq!(refusal.cause, "`lines` is covered by the dialog `sure`");
}

#[test]
fn problems_tell_what_a_picture_would_show() {
    let mut stage = stage();
    let mut tell = |describe: &mut dyn FnMut(&mut Ui)| {
        stage.frame(|ui| describe(ui));
        stage.ui.problems()
    };
    let one = |list: Vec<Problem>, kind: ProblemKind, path: &str| {
        let texts: Vec<String> = list.iter().map(Problem::to_string).collect();
        assert_eq!(list.iter().map(|p| (p.kind, p.path.as_str())).collect::<Vec<_>>(), [(kind, path)], "{texts:?}");
        assert!(!list[0].cause.is_empty() && !list[0].fix.is_empty());
    };
    let list = tell(&mut |ui| {
        ui.width(120).panel(|ui| ui.label("A very long name of a place"));
    });
    one(list, ProblemKind::Cut, "a-very-long-name");
    let list = tell(&mut |ui| {
        ui.height(60).panel(|ui| (0..3).for_each(|_| ui.paragraph("Words")));
    });
    assert!(list.iter().any(|p| p.kind == ProblemKind::Overflow), "{list:?}");
    let list = tell(&mut |ui| {
        ui.panel(|ui| {
            ui.stack(|ui| {
                let _ = ui.button("Under");
                let _ = ui.offset(10, 10).button("Over");
            });
        });
    });
    one(list, ProblemKind::Overlap, "over");
    // A click anywhere on a text goes on, and one on the button does not.
    let glass = |ui: &mut Ui, below: &mut dyn FnMut(&mut Ui)| {
        ui.panel(|ui| {
            ui.stack(|ui| {
                below(ui);
                let _ = ui.width(200).height(40).hotspot("next");
            });
        });
    };
    assert_eq!(tell(&mut |ui| glass(ui, &mut |ui| ui.label("Words"))).len(), 0);
    let list = tell(&mut |ui| {
        glass(ui, &mut |ui| {
            let _ = ui.button("Under");
        });
    });
    assert!(list.iter().any(|p| p.kind == ProblemKind::Overlap && p.path == "next"), "{list:?}");
    let list = tell(&mut |ui| {
        let _ = ui.anchor(Anchor::Right).offset(-100, 0).button("Away");
    });
    one(list, ProblemKind::OffScreen, "away");
    let list = tell(&mut |ui| ui.panel(|ui| ui.color(Color::hex(0x333a40ff)).label("Faint")));
    one(list, ProblemKind::Contrast, "faint");
    let list = tell(&mut |ui| {
        ui.label("Over");
        ui.label("the world");
    });
    one(list, ProblemKind::Contrast, "over");
    let list = tell(&mut |ui| {
        let _ = ui.width(14).height(14).icon_button(Icon::Close, "Close");
    });
    one(list, ProblemKind::SmallTarget, "close");
    let list = tell(&mut |ui| {
        let _ = ui.button("Buy");
        let _ = ui.button("Buy");
    });
    one(list, ProblemKind::Duplicate, "buy-2");
    let list = tell(&mut |ui| {
        let _ = ui.button("");
    });
    one(list, ProblemKind::Nameless, "button");
    let list = tell(&mut |ui| {
        ui.modal("Wait", &mut true, |ui| ui.label("Loading"));
    });
    one(list, ProblemKind::Unreachable, "wait");
}

#[test]
fn the_pages_of_the_example_have_no_problems_in_any_window() {
    for (width, height) in [(1280, 720), (1920, 1080), (3440, 1440), (1024, 768), (540, 960)] {
        for page in [Page::Menu, Page::Settings, Page::Inventory, Page::Hud, Page::Journal] {
            for tab in 0..if page == Page::Settings { 4 } else { 1 } {
                let mut stage = Stage::new(width, height);
                let mut game = Game { tab, ..Game::at(page) };
                stage.frame(|ui| game.describe(ui));
                let problems: Vec<String> = stage.ui.problems().iter().map(Problem::to_string).collect();
                assert_eq!(problems, [""; 0], "{page:?} {tab} at {width}x{height}");
            }
        }
    }
}

#[test]
fn anchors_keep_to_the_safe_edges_of_every_window() {
    for (width, height) in [(1280., 720.), (3440., 1440.), (720., 1280.)] {
        let mut stage = Stage::new(width as u32, height as u32);
        stage.screen.safe = [100., 20., 0., 40.];
        stage.frame(|ui| {
            ui.hud(|ui| {
                for (name, anchor) in [("a", Anchor::TopLeft), ("b", Anchor::BottomRight), ("c", Anchor::Bottom)] {
                    ui.anchor(anchor).id(name).width(50).height(30).panel(|_| ());
                }
            });
        });
        let scale = f64::from(stage.screen.scale());
        let rect = |name: &str| {
            let rect = stage.ui.get(name).unwrap().rect;
            (rect.position * scale, rect.end() * scale)
        };
        let margin = f64::from(stage.ui.theme().space.margin) * scale;
        let near = |a: Vec2, b: Vec2| assert!((a - b).length() < 1.5 * scale, "{a:?} {b:?}");
        near(rect("a").0, Vec2::new((100. + margin) as f32, (20. + margin) as f32));
        near(rect("b").1, Vec2::new((width - margin) as f32, (height - 40. - margin) as f32));
        let middle = (rect("c").0.x() + rect("c").1.x()) * 0.5;
        assert!((middle - (100. + width) * 0.5).abs() < 1.5 * scale);
    }
}

#[test]
fn a_hud_can_be_one_part_at_an_anchor() {
    let mut stage = Stage::new(1280, 720);
    stage.frame(|ui| {
        ui.anchor(Anchor::TopLeft).id("score").hud(|ui| ui.label("12"));
        ui.anchor(Anchor::TopRight).id("time").hud(|ui| ui.label("0:10"));
    });
    let rect = |name: &str| stage.ui.get(name).unwrap().rect;
    assert!(rect("score").end().x() < 200. && rect("time").position.x() > 1000.);
    let problems: Vec<String> = stage.ui.problems().iter().map(Problem::to_string).collect();
    assert_eq!(problems, [""; 0]);
}

#[test]
fn a_theme_is_data_and_a_wrong_one_is_explained() {
    let text = "[colors]\naccent = \"#40c0ff\"\n[space]\ncontrol = 60\n[motion]\nchange = 0\n";
    let value: Value = toml::from_str(text).unwrap();
    let theme: Theme = parse(&value).unwrap();
    assert_eq!(theme.colors.accent, Color::hex(0x40c0ffff));
    assert_eq!(theme.colors.text, Theme::default().colors.text);
    let mut stage = stage();
    stage.ui.set_theme(theme);
    stage.frame(|ui| {
        let _ = ui.button("Large");
    });
    assert_eq!(stage.ui.get("large").unwrap().rect.size.y, 60.);
    let wrong: Value = toml::from_str("[colors]\nacent = \"#fff\"").unwrap();
    let fault = parse::<Theme>(&wrong).unwrap_err();
    assert!(fault.to_string().contains("accent"), "{fault}");
}

#[test]
fn the_same_time_gives_the_same_picture() {
    let play = || {
        let mut stage = Stage::new(640, 360);
        let mut game = Game::at(Page::Menu);
        stage.frame(|ui| game.describe(ui));
        stage.ui.act("menu/quit", Act::Click).unwrap();
        let mut pictures = Vec::new();
        for _ in 0..4 {
            stage.frame(|ui| game.describe(ui));
            pictures.push(stage.picture(0.).unwrap());
        }
        // The rest of the animation at once.
        stage.ui.finish_animations();
        stage.frame(|ui| game.describe(ui));
        pictures.push(stage.picture(0.).unwrap());
        stage.wait(1., |ui| game.describe(ui));
        pictures.push(stage.picture(0.).unwrap());
        pictures
    };
    let (a, b) = (play(), play());
    for (a, b) in a.iter().zip(&b) {
        assert_eq!(a.mismatches(b).unwrap(), 0);
    }
    assert!(a[0].mismatches(&a[1]).unwrap() > 1000, "the dialog comes in");
    assert_eq!(a[4].mismatches(&a[5]).unwrap(), 0, "it has arrived");
}

#[test]
fn events_and_acts_can_come_from_a_file() {
    let event: Event = parse(&json!({"Key": {"key": "Enter", "down": true}})).unwrap();
    assert_eq!(event, Event::key(Key::Enter));
    for act in [Act::Click, Act::Set(json!(0.5)), Act::Type("a".into()), Act::Scroll(-2.), Act::DragTo("b".into())] {
        assert_eq!(parse::<Act>(&act.to_value()).unwrap(), act);
    }
}

#[test]
fn acts_on_rows_far_away_come_one_after_the_other() {
    let mut stage = stage();
    let (mut bought, mut weapon, mut taken) = (Vec::new(), 0, 0);
    let mut page = |ui: &mut Ui| {
        ui.height(200).list("items", 10_000, |ui, row| {
            if ui.button("Buy").clicked() {
                bought.push(row);
            }
        });
        // Its middle is not a choice, so a click takes what is chosen.
        taken += u32::from(ui.radial("wheel", &mut weapon, &["Bow", "Axe", "Rope"]).clicked());
    };
    stage.frame(&mut page);
    for row in [500, 9000, 3] {
        stage.ui.act(&format!("items/{row}/buy"), Act::Click).unwrap();
    }
    stage.ui.act("items/7/sell", Act::Click).unwrap();
    stage.ui.act("wheel", Act::Set(json!("Rope"))).unwrap();
    stage.ui.act("wheel", Act::Click).unwrap();
    stage.wait(0.1, &mut page);
    let refused: Vec<String> = stage.ui.take_refused().iter().map(|fault| fault.cause.clone()).collect();
    assert_eq!((bought, weapon, taken), (vec![500, 9000, 3], 2, 1));
    assert!(refused.len() == 1 && refused[0].contains("items/7/sell"), "{refused:?}");
}

/// Whoever says how wide a dialog is has a reason, and the colour of a row is meant for what is in it.
#[test]
fn a_place_of_the_window_is_not_moved_by_the_margin() {
    let mut stage = stage();
    for _ in 0..3 {
        stage.frame(|ui| {
            let _ = ui.at(100., 60.).width(64).height(64).hotspot("cell");
            let _ = ui.at(4., 2.).width(20).height(20).hotspot("edge");
        });
    }
    let at = |id: &str| stage.ui.get(id).unwrap().rect.position;
    assert_eq!((at("cell"), at("edge")), (Vec2::new(100., 60.), Vec2::new(4., 2.)));
}

#[test]
fn a_width_wins_and_a_row_hands_its_colour_on() {
    let mut stage = stage();
    let mut dialog = |ask: &dyn Fn(&mut Ui)| {
        for _ in 0..40 {
            stage.frame(|ui| {
                ask(ui);
                ui.modal("Shop", &mut true, |ui| {
                    let _ = ui.width(Length::Part(1.)).button("Buy");
                });
            });
        }
        stage.ui.get("shop/buy").unwrap().rect.size.x
    };
    let usual = dialog(&|_| {});
    let large = dialog(&|ui| _ = ui.width(1100));
    let small = dialog(&|ui| _ = ui.width(260));
    let limited = dialog(&|ui| _ = ui.width(1100).max_width(700));
    let told = format!("{usual} {large} {small} {limited}");
    assert!(usual < 560. && large > 1000. && small < 260. && (600. ..700.).contains(&limited), "{told}");

    let dark = Color::hex(0x333a40ff);
    for _ in 0..40 {
        stage.frame(|ui| {
            ui.panel(|ui| {
                ui.color(dark).row(|ui| {
                    ui.label("Faint");
                    ui.color(Tone::Good).label("Own");
                    let _ = ui.button("Button");
                });
                ui.label("Not in it");
            });
        });
    }
    let faint: Vec<String> = kinds(&stage).into_iter().map(|(_, path)| path).collect();
    assert_eq!(faint, ["faint"]);
}
