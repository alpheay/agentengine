use super::*;
use crate::prelude::*;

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
            .action("wave", ["v"]);
    }
    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.world();
        let hero = world.spawn("hero");
        world.insert(hero, Transform::default());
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
        send.extend(input.pressed("mouse left").then_some(Command::Shoot));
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
        for command in step.commands {
            match command {
                Command::Walk(by) => self.place += by * 0.1,
                Command::Jump => self.early = 3,
                Command::Dash if self.cooldown > 0 => {
                    step.refuse("dash", format!("cooldown, {} ticks left", self.cooldown));
                }
                Command::Dash => (self.place, self.cooldown) = (self.place + 2., 40),
                Command::Shoot => step.log("bang"),
                Command::Buy => self.coins += 1,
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
        &["free -> wave\n", "the game never asked for \"wave\"", "it asked for `dash`"],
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
