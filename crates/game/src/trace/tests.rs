use super::*;
use crate::prelude::*;
use crate::session::Session;
use agentengine_platform::{Input as Event, KEY_D, KEY_E, KEY_SPACE};
use agentengine_remote::{Input as Asked, RenderSide};

/// Somebody who walks, jumps and dashes beside a ball that never lies still, with a page and a button in front of it.
#[derive(Clone, Reflect)]
struct Hall {
    world: World,
    clock: f64,
    ball: f32,
    place: f32,
    height: f32,
    speed: f32,
    /// A jump that comes a little too early is kept for so many ticks.
    early: u32,
    cooldown: u32,
    paused: bool,
    over: bool,
    /// Which page is open: none, a dialog, or a field for a name beside the game.
    page: String,
    name: String,
    coins: u32,
    zoom: f32,
}

/// What a press of `hop` leaves behind, whether anything comes of it or not.
#[derive(Clone, Default, Reflect, Component)]
struct Legs {
    held: bool,
    wants: u32,
}

static DRIFT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

#[derive(Clone, Reflect)]
enum Command {
    Walk(f32),
    Jump,
    Dash,
    Shoot,
    Buy,
    Open(String),
    Name(String),
    Fall,
    Save,
    Load,
    Drift,
    Fire,
    Loose,
    Knock,
    Unlock,
    Fight,
    Zoom(f32),
    Hop,
}
impl Game for Hall {
    const NAME: &str = "hall";
    type Command = Command;
    fn settings(settings: &mut Settings) {
        settings
            .bindings
            .axis("walk", ["a/d", "pad left x"])
            .action("jump", ["space", "pad south"])
            .action("dash", ["shift"])
            .action("fire", ["f"])
            .action("bow", ["b"])
            .action("hop", ["h"])
            .action("wave", ["v"]);
    }
    fn types(types: &mut Types) {
        types.add::<Legs>();
    }
    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.world();
        let hero = world.spawn("hero");
        world.with(hero, Transform::default()).with(hero, Legs::default());
        Ok(Self {
            world,
            clock: 0.,
            ball: 0.,
            place: 0.,
            height: 0.,
            speed: 0.,
            early: 0,
            cooldown: 0,
            paused: false,
            over: false,
            page: String::new(),
            name: String::new(),
            coins: 0,
            zoom: 0.,
        })
    }
    fn playtest(&self, bot: &mut Bot) {
        bot.lost(self.over);
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if input.pressed("escape") {
            send.push(Command::Open("pause".into()));
        }
        if self.paused {
            return;
        }
        let walk = input.axis("walk");
        send.extend((walk != 0.).then_some(Command::Walk(walk)));
        send.extend(input.pressed("jump").then_some(Command::Jump));
        send.extend(input.pressed("dash").then_some(Command::Dash));
        send.extend(input.pressed("hop").then_some(Command::Hop));
        send.extend(input.pressed("mouse left").then_some(Command::Shoot));
        send.extend(input.held("fire").then_some(Command::Fire));
        send.extend(input.released("bow").then_some(Command::Loose));
        send.extend((input.wheel().y != 0.).then_some(Command::Zoom(input.wheel().y)));
        if self.page == "chat" && !input.text().is_empty() {
            send.push(Command::Name(self.name.clone() + input.text()));
        }
        // Nobody has bound this one.
        _ = input.pressed("crouhc");
    }
    fn step(&mut self, step: &mut Step<Command>) {
        self.clock += step.seconds;
        self.ball = (self.clock * 3.).sin() as f32;
        if self.over {
            return;
        }
        self.cooldown = self.cooldown.saturating_sub(1);
        self.early = self.early.saturating_sub(1);
        self.world.each::<&mut Legs>(|_, legs| *legs = Legs { held: false, wants: legs.wants.saturating_sub(1) });
        for command in step.commands {
            match command {
                Command::Walk(by) => self.place += by * 0.1,
                Command::Jump => self.early = 3,
                Command::Dash if self.cooldown > 0 => {
                    step.refuse("dash", format_args!("cooldown, {} ticks left", self.cooldown));
                }
                Command::Dash => (self.place, self.cooldown) = (self.place + 2., 40),
                Command::Shoot => step.log("bang"),
                Command::Buy => self.coins += 1,
                Command::Fire if self.cooldown > 0 => {
                    step.refuse("fire", format_args!("cooldown, {} ticks left", self.cooldown));
                }
                Command::Fire => (self.coins, self.cooldown) = (self.coins + 1, 12),
                Command::Loose => self.coins += 1,
                Command::Knock if self.place > 1. => {
                    self.name = "It is locked.".into();
                    step.refuse("door", "locked");
                }
                Command::Knock => step.refuse("door", "too far away"),
                Command::Unlock => step.keep("levels", 3),
                Command::Fight => step.music("battle"),
                Command::Zoom(by) => self.zoom += by,
                Command::Hop => {
                    self.world.each::<&mut Legs>(|_, legs| *legs = Legs { held: true, wants: 8 });
                    match self.coins {
                        0 => self.coins = 1,
                        1 => (self.coins, self.place) = (2, self.place + 1.),
                        _ => {}
                    }
                }
                Command::Open(page) => self.page.clone_from(page),
                Command::Name(name) => self.name.clone_from(name),
                // What it takes is not in the state, so nobody can compute it again.
                Command::Drift => self.place += DRIFT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) as f32,
                Command::Save => step.save("auto"),
                Command::Load => step.load("auto"),
                Command::Fall => panic!("there is no floor"),
            }
        }
        if self.early > 0 && self.height == 0. {
            (self.speed, self.early) = (6., 0);
            step.sound("jump", ());
        }
        self.speed -= 0.4;
        self.height = (self.height + self.speed / 60.).max(0.);
        if self.height == 0. {
            self.speed = 0.;
        }
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        match self.page.as_str() {
            "pause" => {
                let mut open = true;
                ui.modal("Pause", &mut open, |ui| {
                    _ = ui.button("Go on");
                });
                send.extend((!open).then(|| Command::Open(String::new())));
            }
            "name" => {
                let mut name = self.name.clone();
                if ui.anchor(Anchor::TopRight).width(200).autofocus().text_field("Name", &mut name).changed() {
                    send.push(Command::Name(name));
                }
            }
            "title" => _ = ui.button("Play"),
            "shop" => {
                ui.anchor(Anchor::TopLeft).id("shop").panel(|ui| {
                    if ui.no_focus().button("Buy").clicked() {
                        send.push(Command::Buy);
                    }
                    _ = ui.no_focus().disabled(true).button("Sell");
                });
            }
            _ => {}
        }
    }
}

fn hall() -> Play<Hall> {
    let mut play = Play::<Hall>::new(1).unwrap();
    play.step(5);
    play
}
fn on(page: &str) -> Play<Hall> {
    let mut play = hall();
    play.set("page", page).unwrap();
    play
}
fn trace(play: &mut Play<Hall>, act: impl FnOnce(&mut Play<Hall>) -> &mut Play<Hall>) -> Trace {
    let mut plain = None;
    let trace = play
        .trace(|play| {
            act(play);
            plain = Some((play.tick(), play.hash()));
        })
        .unwrap();
    // A question changes nothing, and the ticks go again as they had gone.
    assert_eq!(Some((play.tick(), play.hash())), plain);
    assert!(trace.notes.iter().all(|note| !note.contains("another way")), "{trace}");
    assert!(trace.to_string().lines().count() <= 30, "{trace}");
    trace
}
/// What comes of one key.
#[track_caller]
fn tap(play: &mut Play<Hall>, key: &str, verdict: Verdict, lines: &[&str]) {
    let trace = trace(play, |play| play.press(key).step(30));
    assert_eq!(trace.inputs.len(), 1, "{trace}");
    assert_eq!(trace.inputs[0].verdict, verdict, "{trace}");
    has(&trace, lines);
}
#[track_caller]
fn has(trace: &Trace, lines: &[&str]) {
    let text = trace.to_string();
    for line in lines {
        assert!(text.contains(line), "{line:?} is missing in\n{text}");
    }
}

#[test]
fn a_key_that_works_tells_all_of_its_way() {
    let mut play = hall();
    tap(
        &mut play,
        "space",
        Verdict::Works { ticks: 1 },
        &[
            "space, tick 6: free -> jump -> asked for -> command jump\n",
            // The clock and the ball move too, and nobody hears of them.
            "  tick 6: height 0 -> 0.093; speed 0 -> 5.6\n",
            "  then: sound jump (6)\n",
            "  tick 65: all is again as without it\n",
            "  works after 1 tick\n",
        ],
    );
}

#[test]
fn a_key_that_nobody_wants_says_so() {
    tap(
        &mut hall(),
        "k",
        Verdict::Unbound,
        &[
            "no action has this key",
            "jump = space or pad south",
            "it asked for `crouhc`, and no action or axis has this name",
        ],
    );
    tap(
        &mut hall(),
        "v",
        Verdict::NeverAsked,
        &["free -> wave\n", "the game never asked for \"wave\"", "it asked for `bow`, `dash`"],
    );
    let mut play = hall();
    play.set("paused", true).unwrap();
    tap(&mut play, "jump", Verdict::NeverAsked, &["the game never asked for \"jump\"", "`paused` is true"]);
}

#[test]
fn what_the_interface_takes_is_told_with_its_path() {
    let eaten = |by: &str| Verdict::Eaten { by: by.into() };
    tap(
        &mut on("pause"),
        "space",
        eaten("pause"),
        &["taken by pause (an open page takes every key)", "eaten by pause"],
    );
    tap(&mut on("name"), "a", eaten("name"), &["a text field with the focus takes what is typed"]);
    // The game hears an action by its name also behind a page. A player has only the key.
    let past = "`space` of a player is taken by `pause`";
    tap(&mut on("pause"), "jump", Verdict::Works { ticks: 1 }, &["by its name -> asked for -> command jump", past]);

    // A page that is no dialog leaves this key to the game, and is the reason all the same.
    let mut play = on("title");
    play.set("paused", true).unwrap();
    tap(
        &mut play,
        "shift",
        Verdict::NeverAsked,
        &["shift, tick 6: free -> dash", "a page is open, where `play` has the focus"],
    );

    // A button that nobody listens to.
    let trace = |play: &mut Play<Hall>, path: &str| self::trace(play, |play| play.click(path).unwrap().step(10));
    let dead = trace(&mut on("pause"), "pause/go-on");
    assert_eq!(dead.inputs[0].verdict, eaten("pause/go-on"), "{dead}");
    has(&dead, &["click pause/go-on, tick 6: taken by pause/go-on", "`Game::ui` sends no command for it"]);

    let trace = self::trace(&mut on("name"), |play| play.act("name", "type", "Bo").unwrap().step(10));
    assert_eq!(trace.inputs[0].verdict, Verdict::Works { ticks: 1 }, "{trace}");
    has(&trace, &["type name, tick 6: taken by name", "command name Bo", "name \"\" -> Bo", "tick 65: still so"]);
}

#[test]
fn a_click_says_what_it_has_hit() {
    // The canvas is 1600 pixels wide, and the interface is laid out in 1280.
    let click =
        |x: f32, y: f32| trace(&mut on("shop"), |play| play.point(x * 1.25, y * 1.25).press("mouse left").step(10));
    has(
        &click(60., 60.),
        &["mouse left, tick 6: taken by shop/buy (it is under the pointer) -> command buy", "coins 0 -> 1"],
    );
    let sell = click(60., 110.);
    assert_eq!(sell.inputs[0].verdict, Verdict::Disabled { by: "shop/sell".into() }, "{sell}");
    has(&click(60., 150.), &["a panel under the pointer, which lets no click through", "eaten by shop"]);
    // It goes to the game, which only writes a line.
    let beside = click(60., 180.);
    assert_eq!(beside.inputs[0].verdict, Verdict::NothingChanged, "{beside}");
    has(
        &beside,
        &["free -> asked for -> command shoot", "then: log \"bang\" (6)", "the click was beside the interface: `shop/"],
    );
}

#[test]
fn a_command_that_does_nothing_says_why() {
    let mut play = hall();
    play.press("space").step(4);
    let early = Verdict::OnlyNoted { paths: vec!["early".into()], ticks: 3 };
    tap(&mut play, "space", early, &["the same 24 ticks later works, so it is up to the moment"]);

    let mut play = hall();
    play.press("dash").step(4);
    let why = "cooldown, 36 ticks left";
    tap(&mut play, "dash", Verdict::Refused { why: why.into() }, &["command dash", "refused: cooldown, 36 ticks left"]);

    let mut play = hall();
    play.set("over", true).unwrap();
    tap(&mut play, "space", Verdict::NothingChanged, &["command jump", "the game is lost already", "`over` is true"]);
}

/// Two that work are not the same if something else came of them. What a component of the game writes down about a press
/// is one note, in however many fields.
#[test]
fn a_press_that_was_only_written_down_did_not_work() {
    let trace = trace(&mut hall(), |play| {
        (0..3).for_each(|_| _ = play.press("h").step(20));
        play
    });
    let all: Vec<_> = trace.inputs.iter().map(|one| one.verdict.name()).collect();
    assert_eq!(all, ["works", "works", "only_noted"], "{trace}");
    has(&trace, &["place 0 -> 1", "only world/hero/legs/held, world/hero/legs/wants changed for 8 ticks"]);
    assert!(!trace.to_string().contains("the same in tick"), "{trace}");
}

#[test]
fn whoever_cannot_be_computed_again_is_told() {
    let trace = hall().trace(|play| _ = play.send(Command::Drift).step(5)).unwrap();
    has(&trace, &["note: computed again, these ticks went another way"]);
}

#[test]
fn what_is_in_no_state_counts_too() {
    let trace = trace(&mut hall(), |play| play.send(Command::Save).step(5).send(Command::Load).step(5));
    let all: Vec<_> = trace.inputs.iter().map(|one| (&*one.name, one.verdict.clone())).collect();
    assert_eq!(
        all,
        [("send save", Verdict::Works { ticks: 1 }), ("send load", Verdict::Works { ticks: 1 })],
        "{trace}"
    );
    has(&trace, &["then: saves `auto` (6)", "then: loads the saved game `auto` (11)"]);
}

#[test]
fn hands_that_do_nothing_new_are_found() {
    let trace = trace(&mut hall(), |play| play.axis("pad left x", 0.15).step(10));
    assert_eq!(trace.inputs[0].verdict, Verdict::DeadZone { moved: 0.15, dead: 0.2 }, "{trace}");
    let mut play = hall();
    play.hold("space").step(40);
    tap(&mut play, "space", Verdict::DownAlready, &["release it first"]);
}

#[test]
fn every_input_has_its_own_answer() {
    let trace = trace(&mut hall(), |play| {
        play.hold("d").step(20).press("space").step(10).press("space").step(10).press("k").step(5).release("d");
        play.step(20).send(Command::Dash).step(3).press("dash").step(3)
    });
    let all: Vec<_> = trace.inputs.iter().map(|one| (one.name.as_str(), one.tick, one.verdict.name())).collect();
    let wanted = [
        ("d", 6, "works"),
        ("space", 26, "works"),
        ("space", 36, "only_noted"),
        ("k", 46, "unbound"),
        ("send dash", 71, "works"),
        ("dash", 74, "refused"),
    ];
    assert_eq!(all, wanted, "{trace}");
    // Without `d` it would still have jumped, so each stands for itself.
    assert_eq!(trace.find("space").unwrap().changed.len(), 2, "{trace}");
}
#[test]
fn ticks_without_input_say_so() {
    let mut play = hall();
    has(&trace(&mut play, |play| play.step(10)), &["nothing was pressed or sent in these ticks"]);
    play.hold("d").step(5);
    has(&trace(&mut play, |play| play.step(10)), &["nothing began in these ticks: `d` was down before them"]);
}

#[test]
fn a_running_game_knows_its_last_ticks() {
    let mut host = Host::new(crate::session::Session::<Hall>::new(1, None, ".".into()).unwrap());
    host.remember();
    let press = |host: &mut Host<Hall>, key: &str| {
        host.key(key, true, None).unwrap();
        host.step();
        host.key(key, false, None).unwrap();
        (0..19).for_each(|_| host.step());
    };
    press(&mut host, "space");
    press(&mut host, "k");
    let hash = host.session.hash();
    let mut ask = |args: Value| host.trace_verb(&args);
    let names = |value: Value| -> Vec<String> {
        value["inputs"].as_array().unwrap().iter().map(|one| one["name"].as_str().unwrap().into()).collect()
    };
    assert_eq!(names(ask(json!({"last": 300})).unwrap()), ["space", "k"]);
    let late = ask(json!({"ticks": [15, 30]})).unwrap();
    assert!(late["text"].as_str().unwrap().contains("no action has this key"), "{late}");
    assert_eq!((late["ticks"].clone(), names(late)), (json!([15, 30]), vec!["k".into()]));
    let fault = ask(json!({"ticks": [500, 600]})).unwrap_err();
    assert!(fault.cause.contains("500..600"), "{fault}");
    assert!(ask(json!({})).unwrap_err().cause.contains("nobody has begun"));
    assert_eq!(host.session.hash(), hash);

    // Who has stopped the game is known afterwards.
    host.session.send(Command::Fall);
    host.step();
    let fall = host.trace_verb(&json!({"last": 30})).unwrap();
    let last = fall["inputs"].as_array().unwrap().last().unwrap().clone();
    assert_eq!((last["name"].as_str(), last["verdict"].as_str()), (Some("send fall"), Some("stopped")), "{fall}");
}

/// A game that runs, as `agentengine run` has started it.
fn running(page: &str) -> Host<Hall> {
    let mut host = Host::new(Session::<Hall>::new(1, None, ".".into()).unwrap());
    host.remember();
    host.session.state.game.page = page.into();
    host.session.edited();
    host.describe_ui(host.size, false).unwrap();
    host
}
fn steps(host: &mut Host<Hall>, ticks: usize) {
    (0..ticks).for_each(|_| host.step());
}
/// As a window does it.
fn window(host: &mut Host<Hall>, event: &Event) {
    if !host.menu.window(event) {
        host.session.controls.input(event);
    }
    host.describe_ui(host.size, false).unwrap();
}
/// A key that is down for so many ticks. After a while the system types it again and again.
fn type_key(host: &mut Host<Hall>, code: u32, text: &str, ticks: usize) {
    for i in 0..ticks {
        if i == 0 || i > 15 && i % 2 == 0 {
            window(host, &Event::Key { code, label: code, down: true, repeat: i > 0 });
            window(host, &Event::Text(text.into()));
        }
        host.step();
    }
    window(host, &Event::Key { code, label: code, down: false, repeat: false });
}
/// Name and verdict of each input, and the text.
fn ask(host: &mut Host<Hall>, args: Value) -> (Vec<(String, String)>, String) {
    let hash = host.session.hash();
    let value = host.trace_verb(&args).unwrap();
    assert_eq!(host.session.hash(), hash);
    let word = |one: &Value, key: &str| one[key].as_str().unwrap().to_owned();
    let inputs = value["inputs"].as_array().unwrap().iter();
    (inputs.map(|one| (word(one, "name"), word(one, "verdict"))).collect(), word(&value, "text"))
}
#[track_caller]
fn finds(host: &mut Host<Hall>, args: Value, wanted: &[(&str, &str)], lines: &[&str]) {
    let (found, text) = ask(host, args);
    let found: Vec<(&str, &str)> = found.iter().map(|(name, verdict)| (name.as_str(), verdict.as_str())).collect();
    assert_eq!(found, wanted, "{text}");
    for line in lines {
        assert!(text.contains(line), "{line:?} is missing in\n{text}");
    }
}

#[test]
fn what_a_key_types_belongs_to_it() {
    // Nobody reads what is typed here, and a long walk leaves room for the jump.
    let mut host = running("");
    type_key(&mut host, KEY_D, "d", 100);
    type_key(&mut host, KEY_SPACE, " ", 5);
    steps(&mut host, 20);
    finds(&mut host, json!({"last": 300}), &[("d", "works"), ("space", "works")], &["command jump"]);
    // It was down before.
    assert_eq!(ask(&mut host, json!({"ticks": [50, 90]})).0, []);

    let mut host = running("chat");
    type_key(&mut host, KEY_E, "e", 20);
    steps(&mut host, 5);
    assert_eq!(host.session.state.game.name, "eee");
    finds(&mut host, json!({"last": 300}), &[("e", "works")], &["free -> asked for -> command name e"]);
    // Without a key it stands for itself.
    host.input(Asked::Text("hey".into())).unwrap();
    steps(&mut host, 5);
    finds(&mut host, json!({"last": 5}), &[("text \"hey\"", "works")], &["command name eeehey"]);

    let mut host = running("name");
    type_key(&mut host, KEY_E, "e", 20);
    steps(&mut host, 5);
    finds(&mut host, json!({"last": 300}), &[("e", "works")], &["taken by name", "command name e"]);
}

#[test]
fn the_last_of_many_inputs_are_looked_at() {
    let trace = trace(&mut hall(), |play| {
        (0..40).for_each(|_| _ = play.press("v").step(1));
        play.press("space").step(30)
    });
    assert_eq!(trace.find("space").unwrap().verdict, Verdict::Works { ticks: 1 }, "{trace}");
    assert_eq!(trace.inputs.iter().filter(|one| one.verdict == Verdict::NotLookedAt).count(), 17, "{trace}");

    // A wheel that is turned is one of them.
    let mut host = running("");
    for i in 0..60 {
        if i % 3 == 0 {
            host.session.controls.input(&Event::Wheel { delta: Vec2::new(0., 1.), at: Vec2::ZERO });
        }
        host.step();
    }
    finds(&mut host, json!({"last": 60}), &[("the wheel", "works")], &["zoom 0 -> 1"]);
}

#[test]
fn a_key_that_has_worked_can_be_refused_while_it_is_down() {
    let hold = |play: &mut Play<Hall>| trace(play, |play| play.hold("f").step(10).release("f").step(20));
    let mut play = hall();
    let first = hold(&mut play);
    assert_eq!(first.inputs[0].verdict, Verdict::Works { ticks: 1 }, "{first}");
    has(&first, &["coins 0 -> 1", "works after 1 tick\n    refused from tick 7 on: cooldown, 11 ticks left"]);
    // Pressed too early, and held until it works.
    let mut play = hall();
    play.press("fire").step(8);
    let late = hold(&mut play);
    assert_eq!(late.inputs[0].verdict, Verdict::Works { ticks: 5 }, "{late}");
    has(&late, &["refused before that, in tick 14: cooldown, 4 ticks left"]);

    // Who has walked to the door is not refused, and the text at the door is no success.
    let door = trace(&mut hall(), |play| play.hold("d").step(20).send(Command::Knock).step(5));
    let all: Vec<_> = door.inputs.iter().map(|one| one.verdict.clone()).collect();
    assert_eq!(all, [Verdict::Works { ticks: 1 }, Verdict::Refused { why: "door: locked".into() }], "{door}");
}

#[test]
fn what_comes_after_the_last_tick_counts() {
    let click = |host: &mut Host<Hall>, ticks: usize| {
        // As `click 75 75` of a script: the button comes up after its tick, and only then the command is sent.
        host.input(Asked::Pointer { x: 75., y: 75. }).unwrap();
        host.input(Asked::Button { name: "left".into(), down: true }).unwrap();
        steps(host, ticks);
        host.input(Asked::Button { name: "left".into(), down: false }).unwrap();
    };
    let bought = &["taken by shop/buy", "command buy", "coins 0 -> 1", "works after 2 ticks"];
    let mut host = running("shop");
    steps(&mut host, 5);
    host.trace_verb(&json!({"start": true})).unwrap();
    click(&mut host, 1);
    finds(&mut host, json!({}), &[("mouse left", "works")], bought);
    finds(&mut host, json!({"last": 300}), &[("mouse left", "works")], bought);
    // Nor has it to come up within the ticks that somebody asks for.
    let mut host = running("shop");
    steps(&mut host, 5);
    click(&mut host, 10);
    steps(&mut host, 20);
    finds(&mut host, json!({"ticks": [1, 8]}), &[("mouse left", "works")], &["command buy", "works after 11 ticks"]);

    // One tick of a walk is one tick of a walk.
    let mut host = running("");
    host.trace_verb(&json!({"start": true})).unwrap();
    host.input(Asked::Key { name: "d".into(), down: true }).unwrap();
    host.step();
    host.input(Asked::Key { name: "d".into(), down: false }).unwrap();
    let still = &["tick 1: place 0 -> 0.1\n", "tick 60: still so"];
    finds(&mut host, json!({}), &[("d", "works")], still);
    finds(&mut host, json!({"last": 1}), &[("d", "works")], still);
}

#[test]
fn a_stick_is_judged_by_how_far_it_goes() {
    let push = |paused: bool, way: &[f32]| {
        let mut host = running("");
        host.session.state.game.paused = paused;
        host.step();
        for value in way {
            host.session.controls.input(&Event::PadAxis { axis: 0, value: *value });
            host.step();
        }
        steps(&mut host, 5);
        ask(&mut host, json!({"last": 300}))
    };
    let (found, text) = push(true, &[0.12, 0.6, 1.]);
    assert_eq!(found, [("pad left x".to_owned(), "never_asked".to_owned())], "{text}");
    assert!(text.contains("`paused` is true"), "{text}");
    let (found, text) = push(false, &[0.08, 0.15, 0.1]);
    assert_eq!(found[0].1, "dead_zone", "{text}");
    assert!(text.contains("0.15 is within the dead zone of 0.2"), "{text}");
}

#[test]
fn each_of_two_presses_has_its_own_end() {
    for key in ["b", "bow"] {
        let twice = trace(&mut hall(), |play| play.press(key).step(1).press(key).step(20));
        let all: Vec<_> = twice.inputs.iter().map(|one| one.verdict.clone()).collect();
        assert_eq!(all, [Verdict::Works { ticks: 2 }, Verdict::Works { ticks: 2 }], "{twice}");
    }
}

#[test]
fn what_is_kept_for_the_player_and_the_music_are_told() {
    let trace = trace(&mut hall(), |play| play.send(Command::Unlock).step(5).send(Command::Fight).step(5));
    assert_eq!(trace.inputs[0].verdict, Verdict::Works { ticks: 1 }, "{trace}");
    has(&trace, &["+ kept/levels 3", "then: music battle (11)"]);
}

#[test]
fn a_recording_that_has_ended_gives_no_commands() {
    let mut old = Session::<Hall>::new(1, None, ".".into()).unwrap();
    old.keeps = true;
    (0..10).for_each(|_| old.step());
    let mut host = running("");
    host.session.play(old.recorded().unwrap()).unwrap();
    for _ in 0..2 {
        host.key("space", true, Some(1)).unwrap();
        steps(&mut host, 30);
    }
    finds(&mut host, json!({"last": 300}), &[("space", "played"), ("space", "works")], &[]);
}

#[test]
fn the_past_goes_on_behind_a_change() {
    let mut host = running("");
    host.key("space", true, Some(1)).unwrap();
    steps(&mut host, 20);
    let saved = host.session.save();
    host.session.state.game.coins = 5;
    host.session.edited();
    steps(&mut host, 10);
    let note = "note: at tick 20 the game was changed from outside";
    finds(&mut host, json!({"last": 30}), &[("space", "works")], &[note]);
    finds(&mut host, json!({"ticks": [1, 30]}), &[("space", "works")], &[note]);
    assert_eq!(ask(&mut host, json!({"last": 10})).0, []);

    // Back to a saved game, and the last ticks are those that were played last, whatever their numbers.
    host.key("k", true, Some(1)).unwrap();
    steps(&mut host, 5);
    host.session.load(&saved).unwrap();
    host.key("shift", true, Some(1)).unwrap();
    steps(&mut host, 3);
    finds(&mut host, json!({"last": 8}), &[("k", "unbound"), ("shift", "works")], &["went on at tick 20"]);
}

#[test]
fn the_past_says_when_it_goes_another_way() {
    let astray = "computed again, these ticks went another way";
    let mut host = running("");
    steps(&mut host, 5);
    assert!(!ask(&mut host, json!({"last": 5})).1.contains(astray));
    host.session.send(Command::Drift);
    steps(&mut host, 700);
    // Also when the game has gone on since, and up to the next copy of it.
    for ticks in [json!({"last": 700}), json!({"ticks": [1, 20]})] {
        let text = ask(&mut host, ticks).1;
        assert!(text.contains(astray), "{text}");
    }
}
