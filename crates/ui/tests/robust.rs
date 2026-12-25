//! Nothing that a player, a window or a program does may stop the game.
mod common;
use agentengine_canvas::Image;
use agentengine_core::Vec2;
use agentengine_ui::*;
use common::*;

/// Every widget with nothing in it, or with values that make no sense.
fn odd(ui: &mut Ui, text: &mut String) {
    let (mut index, mut number, mut whole) = (7, f32::NAN, 250_u8);
    let none: [&str; 0] = [];
    ui.scroll(|ui| {
        ui.label("");
        ui.label("two\nlines");
        ui.paragraph("");
        ui.rich(&[]);
        ui.tabs("tabs", &mut index, &none);
        ui.dropdown("Nothing", &mut index, &none);
        ui.radial("wheel", &mut index, &none);
        ui.slider("Lost", &mut number, 0.0..=1.0);
        ui.slider("Same", &mut whole, 5..=5);
        ui.stepper("Turned", &mut whole, std::ops::RangeInclusive::new(9, 2));
        ui.number("Number", &mut number, 0.0..=0.0);
        ui.progress("bar", f64::INFINITY);
        ui.grid(0, |ui| ui.label("cell"));
        ui.height(50).list("none", 0, |_, _| unreachable!());
        ui.height(50).list("many", usize::MAX / 1024, |ui, row| ui.label(row.to_string()));
        ui.width(-5).height(0).row_height(0).table("table", &[], 3, Some(9), |_, _, _| ());
        ui.width(f64::NAN).button("Wide").clicked();
        ui.text_field("Text", text);
        ui.text_area("", text);
        ui.wrap().row(|ui| (0..3).for_each(|_| ui.space(1e9)));
        ui.modal("", &mut (index == 3), |_| ());
    });
}

#[test]
fn odd_values_and_tiny_windows_are_no_trouble() {
    for (width, height) in [(0, 0), (1, 1), (40, 900), (900, 40), (1280, 720)] {
        let mut stage = Stage::new(width, height);
        let mut text = "a\r\nb\t🏳️‍🌈".to_owned();
        for key in [Key::Down, Key::Right, Key::Enter, Key::End, Key::PageUp, Key::Left, Key::Escape, Key::Tab] {
            stage.key(key);
            stage.frame(|ui| odd(ui, &mut text));
            stage.ui.input(Event::Text("ä".into()));
            stage.ui.input(Event::Wheel(Vec2::new(3., -500.)));
            assert!(!stage.ui.tree().to_string().contains("NaN"), "{}", stage.ui.tree());
            stage.ui.problems();
        }
    }
}

#[test]
fn longer_words_show_what_has_no_room_for_them() {
    let mut stage = stage();
    let page = |ui: &mut Ui| {
        ui.anchor(Anchor::Center).id("page").panel(|ui| {
            ui.width(150).id("go").label("Walk to the gate");
            ui.id("free").label("Walk to the gate");
        });
    };
    let wrong = |stage: &Stage| -> Vec<String> { stage.ui.problems().into_iter().map(|one| one.path).collect() };
    stage.frame(page);
    assert!(wrong(&stage).is_empty(), "{:?}", wrong(&stage));
    stage.ui.lengthen(true);
    stage.frame(page);
    assert_eq!(wrong(&stage), ["page/go"]);
    stage.ui.lengthen(false);
    stage.frame(page);
    assert!(wrong(&stage).is_empty() && stage.text("page/go") == "Walk to the gate");
}

#[test]
fn a_time_that_jumps_is_no_trouble() {
    let mut stage = stage();
    let mut game = Game::at(Page::Settings);
    for time in [0., 5., 5., 1., f64::MAX, 0., f64::NAN, 1.] {
        stage.screen.time = time;
        stage.ui.input(Event::Stick(Vec2::new(0., 1.)));
        stage.ui.input(Event::Wheel(Vec2::new(0., -2.)));
        stage.frame(|ui| game.describe(ui));
    }
    assert_ne!(stage.focus(), "");
}

#[test]
fn a_picture_keeps_its_shape() {
    let mut stage = stage();
    let image = Image::new("art/banner.png", 200, 100);
    stage.frame(|ui| {
        ui.image(&image);
        ui.id("half").width(100).image(&image);
        ui.id("low").height(25).image(&image);
        ui.id("free").width(30).height(30).image(&image);
    });
    let sizes = ["banner.png", "half", "low", "free"].map(|path| {
        let size = stage.ui.get(path).unwrap().rect.size;
        [size.x, size.y]
    });
    assert_eq!(sizes, [[200., 100.], [100., 50.], [50., 25.], [30., 30.]]);
}

/// Numbers that look random, the same in every run.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % sides
    }
}

#[test]
fn whatever_a_player_does_there_is_a_focus_and_the_same_again_gives_the_same() {
    let keys = [
        Key::Up,
        Key::Down,
        Key::Left,
        Key::Right,
        Key::Enter,
        Key::Escape,
        Key::Tab,
        Key::Space,
        Key::PageDown,
        Key::Home,
        Key::End,
        Key::Backspace,
        Key::Char('z'),
    ];
    let pads = [Pad::Up, Pad::Down, Pad::Left, Pad::Right, Pad::A, Pad::B, Pad::X, Pad::RightShoulder];
    let play = |seed: u64| {
        let mut dice = Dice(seed);
        let mut stage = Stage::new(1280, 720);
        let mut game = Game::at(Page::Settings);
        for step in 0..1500 {
            let down = dice.roll(2) == 0;
            let at = Vec2::new(dice.roll(1280) as f32, dice.roll(720) as f32);
            let event = match dice.roll(10) {
                0..3 => Event::Pointer(at),
                3 => Event::Button { button: [Button::Left, Button::Left, Button::Right][dice.roll(3) as usize], down },
                4 => Event::Wheel(Vec2::new(0., dice.roll(9) as f32 - 4.)),
                5 | 6 => {
                    let mods = Mods { shift: dice.roll(4) == 0, command: dice.roll(4) == 0, alt: false };
                    Event::Key { key: keys[dice.roll(13) as usize], down, repeat: false, mods }
                }
                7 => Event::Pad { button: pads[dice.roll(8) as usize], down },
                8 => Event::Stick(Vec2::new(dice.roll(3) as f32 - 1., dice.roll(3) as f32 - 1.)),
                _ if dice.roll(12) == 0 => Event::Blur,
                _ => Event::Text("né".into()),
            };
            stage.ui.input(event);
            if dice.roll(3) > 0 {
                stage.frame(|ui| game.describe(ui));
                if game.page != Page::Hud || game.wheel {
                    assert_ne!(stage.focus(), "", "seed {seed}, step {step}\n{}", stage.ui.tree());
                } else if dice.roll(6) == 0 {
                    game.page = [Page::Menu, Page::Inventory, Page::Journal, Page::Settings][dice.roll(4) as usize];
                    game.wheel = false;
                }
            }
        }
        stage.frame(|ui| game.describe(ui));
        stage.ui.tree().to_string()
    };
    for seed in 1..9 {
        assert_eq!(play(seed), play(seed), "seed {seed}");
    }
}

/// A field without a label takes the room there is, or as much as its text needs if it says how narrow it can be.
#[test]
fn a_field_that_can_be_narrow_is_as_wide_as_its_text() {
    let mut stage = stage();
    let mut wide = |least: Option<f64>, text: &str| {
        stage.frame(|ui| {
            ui.row(|ui| {
                least.map(|least| ui.min_width(least));
                let _ = ui.id("field").dropdown("", &mut 0, &[text]);
            });
        });
        stage.ui.get("field").unwrap().rect.size.x
    };
    let (usual, short) = (wide(None, "Up"), wide(Some(100.), "Up"));
    let long = wide(Some(100.), "The right stick, turned around");
    assert!(usual == 240. && short == 100. && long > 200., "{usual} {short} {long}");
}
