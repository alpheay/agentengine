//! What belongs to the player: settings, keys, progress and a gamepad that shakes.
use crate::Rumble;
use crate::host::Host;
use crate::menu::Menu;
use crate::player::{FILE, Player};
use crate::prelude::*;
use crate::session::Session;
use agentengine_platform::Input;
use agentengine_reflect::find;
use agentengine_sim::check;
use std::path::PathBuf;

#[derive(Clone, Reflect)]
struct Climb {
    /// How far this climb has come, and from where it has begun.
    height: u32,
    from: u32,
    page: bool,
}
#[derive(Clone, Reflect)]
enum Command {
    Up,
    Page(bool),
    Save,
    Load,
}
impl Game for Climb {
    const NAME: &'static str = "climb";
    type Command = Command;
    fn settings(settings: &mut Settings) {
        let keys = &mut settings.bindings;
        keys.group("Moving").action("up", ["space", "pad south"]).axis("walk", ["a/d", "left/right", "pad left x"]);
        keys.group("Other").action("use", ["e", "f", "q", "pad west"]).action("cancel", ["escape", "e"]);
        keys.action("cheat", ["f1"]).label("cheat", "").label("use", "Use a thing");
        keys.axis("gas", ["s/w", "pad left trigger/pad right trigger"]);
    }
    fn new(start: &mut Start) -> Result<Self> {
        let from = start.kept::<u32>("camp").unwrap_or(0);
        Ok(Self { height: from, from, page: false })
    }
    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Up => {
                    self.height += 1;
                    if self.height.is_multiple_of(10) {
                        step.keep("camp", self.height);
                        step.rumble(0.5, 0.2).curve = RumbleCurve::Fade;
                    }
                }
                Command::Page(open) => self.page = *open,
                Command::Save => step.save("one"),
                Command::Load => step.load("one"),
            }
        }
    }
    fn preferences(&self) -> Preferences {
        Preferences { music: 0.5, ..Preferences::default() }
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if input.pressed("up") {
            send.push(Command::Up);
        }
    }
    fn draw(&self, frame: &mut Frame) {
        let camp = frame.kept::<u32>("camp").unwrap_or(0);
        frame.text(&format!("camp {camp}"), Vec2::new(20., 20.), 30., Color::WHITE);
    }
    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        if !self.page {
            return;
        }
        ui.anchor(Anchor::Center).width(680).id("page").panel(|ui| {
            ui.preferences(&Preference::ALL);
            ui.max_height(300).scroll(|ui| ui.keys());
            if ui.kept::<u32>("camp").is_some() {
                ui.label("There is a camp");
            }
            if ui.back() {
                send.push(Command::Page(false));
            }
        });
    }
}

fn climb() -> Play<Climb> {
    Play::new(1).unwrap()
}
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("player-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}
fn known(file: &std::path::Path) -> Session<Climb> {
    Session::begin(1, None, file.with_file_name("game"), Player::open(file.into())).unwrap()
}
fn sources(play: &Play<Climb>, action: &str) -> String {
    let bindings = play.controls().bindings();
    bindings.actions().get(action).or_else(|| bindings.axes().get(action)).unwrap().join(", ")
}

#[test]
fn progress_outlives_a_saved_game_and_the_game_itself() {
    let mut play = climb();
    play.send(Command::Save).step(1);
    (0..12).for_each(|_| _ = play.send(Command::Up).step(1).tick());
    assert_eq!((play.game().height, play.kept::<u32>("camp").unwrap()), (12, Some(10)));
    assert!(play.shows("camp 10").unwrap());
    // The saved game is from before the camp, and does not take it back.
    play.send(Command::Load).step(1);
    assert_eq!((play.game().height, play.kept::<u32>("camp").unwrap()), (0, Some(10)));
    play.check().unwrap();
    play.restart().unwrap();
    assert_eq!((play.game().height, play.game().from), (10, 10));
    // What a step has kept or not is a part of what a recording begins with.
    (0..11).for_each(|_| _ = play.send(Command::Up).step(1).tick());
    play.check().unwrap();
    assert_eq!(play.kept::<u32>("camp").unwrap(), Some(20));
    play.keep("camp", 50).restart().unwrap();
    assert_eq!(play.game().from, 50);
    // Somebody has changed the type.
    play.keep("camp", "high").restart().unwrap();
    assert!(play.game().from == 0 && play.log().iter().any(|line| line.contains("`camp` is something else")));
}

#[test]
fn a_recording_and_a_state_bring_along_what_was_kept() {
    let folder = folder("recording");
    let mut session = known(&folder.join(FILE));
    session.change_player("kept/camp", &json!(30)).unwrap();
    session.restart(None).unwrap();
    session.record().unwrap();
    assert!(session.change_player("kept/camp", &json!(31)).is_err(), "the recording could not follow");
    (0..10).for_each(|_| {
        session.send(Command::Up);
        session.step();
    });
    let replay = session.finish().unwrap();
    assert!(check::<crate::State<Climb>>(&replay).unwrap().difference.is_none());
    let state = session.save();
    drop(session);

    // Somebody else, who has kept nothing, looks at both. It does not become theirs.
    let other = folder.join("other").join(FILE);
    let mut session = known(&other);
    assert_eq!(session.state.game.from, 0);
    session.play(replay).unwrap();
    assert_eq!(session.state.game.from, 30);
    (0..10).for_each(|_| session.step());
    assert_eq!((session.state.game.height, session.state.kept.read::<u32>("camp").unwrap()), (40, Some(40)));
    session.restart(None).unwrap();
    assert_eq!(session.state.game.from, 0);
    session.load(&state).unwrap();
    assert_eq!(session.state.kept.read::<u32>("camp").unwrap(), Some(40));
    session.change_player("preferences/volume", &json!(0.5)).unwrap();
    drop(session);
    let player = Player::open(other);
    assert!(player.kept().is_empty() && player.profile.preferences.volume == 0.5);
    assert_eq!(Player::open(folder.join(FILE)).kept().read::<u32>("camp").unwrap(), Some(40));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn preferences_belong_to_the_player_and_never_to_the_state() {
    let mut play = climb();
    play.send(Command::Page(true)).step(1);
    let hash = play.hash();
    play.act("page/volume", "set", 0.5).unwrap().act("page/music", "set", 0.5).unwrap();
    play.act("page/camera-shake", "set", 0).unwrap().act("page/size-of-the-interface", "set", 120).unwrap();
    let now = play.preferences();
    assert_eq!((now.volume, now.music, now.shake, now.interface), (0.5, 0.25, 0., 1.2), "the game has half the music");
    assert_eq!(play.hash(), hash);
    play.step(1).check().unwrap();
    let text = play.ui().unwrap();
    assert!(text.contains("120") && !text.contains("problem"), "{text}");
    assert_eq!(play.act("page/rumble", "set", 0).is_ok(), agentengine_platform::can_rumble());
}

/// A search for a way tries much, and each time from the same moment.
#[test]
fn a_copy_leads_back_to_its_tick() {
    let mut play = climb();
    play.step(5);
    let copy = play.copy();
    let mut ways = Vec::new();
    for _ in 0..2 {
        play.back(&copy).press("space").step(3);
        ways.push((play.tick(), play.hash(), play.game().height));
    }
    assert!(ways[0] == ways[1] && ways[0].2 == 1, "{ways:?}");
    assert!(play.back(&copy).game().height == 0 && play.tick().0 == 5);
}

#[test]
fn a_page_changes_keys_shows_conflicts_and_brings_them_back() {
    let mut play = climb();
    play.send(Command::Page(true)).step(1);
    let text = play.ui().unwrap();
    assert!(!text.contains("problem") && !text.to_lowercase().contains("cheat"), "{text}");
    assert!(text.contains("Triggers"), "a pair of the gamepad has a short name\n{text}");
    for name in ["Up", "Walk left", "Walk right", "Use a thing", "Moving"] {
        assert!(text.contains(&format!("{name:?}")), "{name}\n{text}");
    }
    // `e` does two things in the game itself, which is no conflict.
    assert!(!text.contains("is also"), "{text}");
    play.click("keys/up-key").unwrap().press("e").step(1);
    assert_eq!(sources(&play, "up"), "e, pad south");
    assert!(play.shows("E is also Cancel, Use a thing").unwrap() && play.shows("E is also Up").unwrap());
    // The game has them at once.
    play.act("keys/up-key", "set", json!({"key": {"char": "j"}})).unwrap().press("escape").step(1);
    play.press("j").step(1);
    assert_eq!(play.game().height, 1);
    play.send(Command::Page(true)).step(1);
    // A second key, the gamepad in whatever field waits for it, and nothing.
    play.click("keys/up-key-2").unwrap().press("k").step(1);
    play.click("keys/up-key").unwrap().press("pad north").step(1);
    assert_eq!(sources(&play, "up"), "j, pad north, k");
    play.click("keys/up-key").unwrap().press("k").step(1);
    assert_eq!(sources(&play, "up"), "k, pad north", "the same key is not there twice");
    play.act("keys/up-key", "focus", ()).unwrap().press("delete").step(1);
    assert_eq!(sources(&play, "up"), "pad north");
    // The third key of an action is not on the page, and stays.
    play.click("keys/use-key-2").unwrap().press("mouse middle").step(1);
    assert_eq!(sources(&play, "use"), "e, mouse middle, q, pad west");
    // The ways of an axis and its stick.
    play.click("keys/walk-minus-key").unwrap().press("j").step(1);
    assert_eq!(sources(&play, "walk"), "j/d, left/right, pad left x");
    play.act("keys/walk-plus-key-2", "focus", ()).unwrap().press("delete").step(1);
    assert_eq!(sources(&play, "walk"), "j/d, left/none, pad left x");
    play.act("keys/walk-pad", "set", "Right stick").unwrap();
    assert_eq!(sources(&play, "walk"), "j/d, left/none, pad right x");
    play.click("keys/walk-reset").unwrap();
    assert_eq!(sources(&play, "walk"), "a/d, left/right, pad left x");
    assert!(play.click("keys/walk-reset").is_err(), "there is nothing left to bring back");
    play.click("keys/reset").unwrap();
    assert_eq!((sources(&play, "up"), sources(&play, "use")), ("space, pad south".into(), "e, f, q, pad west".into()));
    // Escape leaves everything as it was, and does not close the page.
    play.click("keys/up-key").unwrap().press("escape").step(1);
    assert!(play.game().page && sources(&play, "up") == "space, pad south");
    play.check().unwrap();
}

#[test]
fn keys_are_kept_for_the_player_and_new_ones_of_the_game_arrive() {
    let folder = folder("keys");
    let file = folder.join(FILE);
    // The file of an older version has all keys.
    let game = folder.join("game");
    std::fs::create_dir(&game).unwrap();
    std::fs::write(folder.join("input.toml"), "[actions]\nup = [\"u\"]\ncancel = [\"escape\", \"e\"]\n").unwrap();
    let mut session = known(&file);
    assert_eq!(session.controls.bindings().actions()["up"], ["u"]);
    session.controls.rebind("use", &["g"]);
    session.step();
    drop(session);
    // The game has another key now for what the player has not touched, and the old file does not count any more.
    std::fs::write(game.join("input.toml"), "[actions]\nup = [\"i\"]\ncancel = [\"c\"]\n").unwrap();
    let mut session = known(&file);
    let keys = |session: &Session<Climb>| {
        let actions = session.controls.bindings().actions();
        ["up", "use", "cancel"].map(|name| actions[name].join(" "))
    };
    assert_eq!(keys(&session), ["u", "g", "c"]);
    assert_eq!(session.show_player()["keys"], json!({"up": ["u"], "use": ["g"]}));
    // As the game has it is not a choice of the player.
    session.change_player("keys/use", &json!(["e", "f", "q", "pad west"])).unwrap();
    assert!(session.change_player("keys/use", &json!(["nokey"])).is_err());
    assert!(session.change_player("keys/uses", &json!(["e"])).unwrap_err().fix.contains("`use`"));
    session.change_player("keys/up", &json!(null)).unwrap();
    assert_eq!(keys(&session), ["i", "e f q pad west", "c"]);
    std::fs::remove_dir_all(folder).unwrap();
}

/// On a French keyboard the key right of Tab has an A and is where others have Q.
#[test]
fn another_layout_keeps_the_place_and_shows_its_own_letter() {
    let mut host = Host::new(Session::<Climb>::new(1, None, "".into()).unwrap());
    host.session.send(Command::Page(true));
    host.session.step();
    host.act("keys/up-key", agentengine_ui::Act::Click).unwrap();
    let key =
        |code: char, label: char, down| Input::Key { code: code.into(), label: label.into(), down, repeat: false };
    let press =
        |menu: &mut Menu, code, label| menu.window(&key(code, label, true)) && menu.window(&key(code, label, false));
    assert!(press(&mut host.menu, 'Q', 'A'));
    host.describe_ui([1280, 720], true).unwrap();
    assert_eq!(host.session.controls.bindings().actions()["up"][0], "q");
    let text = host.menu.text("page/keys/up-key").unwrap();
    assert!(text.contains("\"A\""), "{text}");
    // Then an American one again.
    host.menu.window(&key('Q', 'Q', true));
    host.describe_ui([1280, 720], true).unwrap();
    assert!(host.menu.text("page/keys/up-key").unwrap().contains("\"Q\""));
}

#[test]
fn an_agent_sees_and_changes_the_player() {
    let mut host = Host::new(Session::<Climb>::new(1, None, "".into()).unwrap());
    let mut ask = |args: Value| host.other("player", &args).unwrap();
    let shown = ask(json!({})).unwrap();
    assert_eq!(
        (&shown["kept"], &shown["preferences"]["volume"], &shown["file"]),
        (&json!({}), &json!(1.), &json!(null))
    );
    assert_eq!(ask(json!({"path": "kept/camp", "value": 7})).unwrap()["kept"], json!({"camp": 7}));
    assert!(ask(json!({"path": "preferences/volum", "value": 1})).unwrap_err().to_string().contains("volume"));
    assert!(ask(json!({"path": "preferences/volume", "value": 100})).is_err());
    assert!(ask(json!({"value": 1})).is_err() && ask(json!({"pth": 1})).is_err());
    host.session.restart(None).unwrap();
    assert_eq!(find(&host.session.state.game, "from").unwrap()[0].1, 7);
}

#[test]
fn a_shake_is_told_and_changes_no_state() {
    let mut play = climb();
    (0..10).for_each(|_| _ = play.send(Command::Up).step(1).tick());
    let expected = Rumble { strong: 0.5, weak: 0.5, seconds: 0.2, curve: RumbleCurve::Fade };
    assert_eq!(play.rumbles(), [(Tick(10), expected)]);
    play.check().unwrap();
}
