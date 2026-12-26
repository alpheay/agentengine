//! What the derives make, as a game uses them.
use agentengine_core::{Color, Quat, Vec3};
use agentengine_reflect::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex};

/// A living thing.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
struct HealthPoints {
    /// Zero is dead.
    #[reflect(min = 0, max = 100, was = "hp")]
    now: i32,
    #[reflect(default = 100)]
    most: i32,
    #[reflect(transient, default)]
    flash: f32,
    #[reflect(skip)]
    cache: Option<std::time::Instant>,
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
enum Mood {
    #[default]
    Calm,
    Angry {
        at: String,
        #[reflect(default = 1.0, min = 0)]
        level: f32,
    },
    Hunts(u32),
    Moves(f32, f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Reflect, Key)]
enum Metal {
    Iron,
    RedGold,
}

#[derive(Clone, Debug, PartialEq, Reflect)]
struct Meters(f32);

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
struct Creature {
    name: String,
    place: Vec3,
    turn: Quat,
    paint: Color,
    reach: Option<Meters>,
    mood: Mood,
    #[reflect(min = -1, max = 1)]
    aim: Vec3,
    purse: BTreeMap<Metal, u32>,
    friends: Vec<Creature>,
    pair: (u8, bool),
}

fn wolf() -> Creature {
    Creature {
        name: "wolf".into(),
        place: Vec3::new(0.1, -0., 2e10),
        turn: Quat::new(0.1, 0.2, 0.3, 0.9),
        reach: Some(Meters(f32::INFINITY)),
        mood: Mood::Angry { at: "you".into(), level: 0.3 },
        purse: [(Metal::RedGold, 3)].into(),
        friends: vec![Creature { name: "cub".into(), mood: Mood::Moves(1., 2.), ..Default::default() }],
        pair: (7, true),
        ..Default::default()
    }
}

fn text(state: &dyn Reflect, path: &str) -> String {
    find(state, path).unwrap().into_iter().map(|(p, v)| format!("{p}={v}")).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_save_gives_the_same_state() {
    let before = wolf();
    let (after, notes) = load::<Creature>(&save(&before)).unwrap();
    assert_eq!((&after, state_hash(&after)), (&before, state_hash(&before)));
    assert!(notes.is_empty());
    assert_eq!(after.place.y.to_bits(), (-0f32).to_bits());
}

/// Written by hand, and without a copy of its own.
#[derive(Clone, Debug, PartialEq)]
struct Halved(f64);

impl Reflect for Halved {
    fn to_value(&self) -> Value {
        (self.0 * 2.).into()
    }
    fn to_save(&self) -> Value {
        self.to_value()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        hash.float(self.0);
    }
    fn set_at(&mut self, _: &[&str], _: &Value, _: &mut Reader) {}
    fn from_value(value: &Value, _: &mut Reader) -> Option<Self> {
        value.as_f64().map(|n| Self(n / 2.))
    }
    fn describe(_: &mut Shapes) -> Shape {
        Shape::Number
    }
}

#[derive(Clone, Reflect)]
struct Lair {
    wolf: Creature,
    health: HealthPoints,
    seen: VecDeque<(char, [Option<Halved>; 2])>,
    metals: BTreeSet<Metal>,
    any: Value,
    #[reflect(skip)]
    drawn: Arc<Mutex<u32>>,
    #[reflect(skip, default = 7)]
    lucky: u8,
}

#[test]
fn a_copy_is_what_a_save_gives() {
    let lair = Lair {
        wolf: wolf(),
        health: HealthPoints { now: 300, most: 50, flash: 0.5, cache: Some(std::time::Instant::now()) },
        seen: [('x', [Some(Halved(0.3)), None])].into(),
        metals: [Metal::Iron].into(),
        any: json!({"a": [1, null]}),
        drawn: Arc::new(Mutex::new(3)),
        lucky: 1,
    };
    let (copy, notes) = copy_with(&lair, Reader::tolerant()).unwrap();
    let (loaded, _): (Lair, _) = load(&save(&lair)).unwrap();
    assert_eq!((state_hash(&copy), state_hash(&loaded)), (state_hash(&lair), state_hash(&lair)));
    assert_eq!((copy.to_save(), notes.len()), (lair.to_save(), 0));
    assert_eq!((&copy.wolf, &copy.health, &copy.seen), (&loaded.wolf, &loaded.health, &loaded.seen));
    // What is not saved begins anew, and nothing leads back.
    assert_eq!((copy.health.flash, copy.health.cache, copy.lucky), (0., None, 7));
    *copy.drawn.lock().unwrap() += 1;
    assert_eq!((*copy.drawn.lock().unwrap(), *lair.drawn.lock().unwrap()), (1, 3));
}

#[test]
fn every_part_has_a_path() {
    let wolf = wolf();
    assert_eq!(text(&wolf, "place"), "place=[0.1,-0.0,20000000000.0]");
    assert_eq!(text(&wolf, "place/x"), "place/x=0.1");
    assert_eq!(text(&wolf, "mood"), r#"mood={"angry":{"at":"you","level":0.3}}"#);
    assert_eq!(text(&wolf, "mood/angry/level"), "mood/angry/level=0.3");
    assert_eq!(text(&wolf, "friends/*/mood/moves/1"), "friends/0/mood/moves/1=2.0");
    assert_eq!(text(&wolf, "purse/red_gold"), "purse/red_gold=3");
    assert_eq!(text(&wolf, "p*r"), r#"pair=[7,true]"#);
    assert_eq!(text(&wolf, "reach"), r#"reach="inf""#);
    assert_eq!(outline(&wolf, "", 1).unwrap()[0].1["friends"], "[1]");
    let fault = find(&wolf, "friends/0/nam").unwrap_err();
    assert_eq!(fault.to_string(), "there is no `nam` in `friends/0` (fix: did you mean `name`?)");
    let fault = find(&wolf, "friends.0.name").unwrap_err();
    assert!(fault.to_string().contains("written with `/`: `friends/0/name`"), "{fault}");
    let fault = write(&mut wolf.clone(), "purse.red_gold", "4").unwrap_err();
    assert!(fault.to_string().contains("written with `/`: `purse/red_gold`"), "{fault}");
}

#[test]
fn set_changes_only_what_it_names() {
    let mut wolf = wolf();
    write(&mut wolf, "mood", r#"{"angry": {"level": 2}}"#).unwrap();
    assert_eq!(wolf.mood, Mood::Angry { at: "you".into(), level: 2. });
    write(&mut wolf, "mood/angry/at", "7").unwrap();
    assert_eq!(wolf.mood, Mood::Angry { at: "7".into(), level: 2. });
    write(&mut wolf, "mood", "calm").unwrap();
    write(&mut wolf, "mood", r#"{"Hunts": 4}"#).unwrap();
    assert_eq!(wolf.mood, Mood::Hunts(4));
    write(&mut wolf, "purse/iron", "9").unwrap();
    write(&mut wolf, "purse/red_gold", "null").unwrap();
    assert_eq!(wolf.purse, [(Metal::Iron, 9)].into());
    write(&mut wolf, "friends/1", r#"{"name": "crow"}"#).unwrap();
    assert_eq!(wolf.friends[1].name, "crow");
    write(&mut wolf, "turn", "[0, 90, 0]").unwrap();
    assert!((wolf.turn.y - 0.5f32.sqrt()).abs() < 1e-6);
    write(&mut wolf, "paint", "#ff0000").unwrap();
    assert_eq!(wolf.paint, Color::rgb(1., 0., 0.));
    write(&mut wolf, "reach", "null").unwrap();
    assert_eq!(wolf.reach, None);
}

#[test]
fn a_problem_changes_nothing_and_says_what_to_do() {
    let mut wolf = wolf();
    let fix = |wolf: &mut Creature, path: &str, text: &str| write(wolf, path, text).unwrap_err().to_string();
    assert_eq!(fix(&mut wolf, "aim/x", "3"), "aim: [3.0,0.0,0.0] is out of range (fix: use -1 to 1)");
    assert_eq!(
        fix(&mut wolf, "", r#"{"name": "x", "plce": 1}"#),
        "`Creature` has no `plce` (fix: did you mean `place`?)"
    );
    assert_eq!(fix(&mut wolf, "mood", "angri"), "mood: `Mood` has no `angri` (fix: did you mean `angry`?)");
}

#[test]
fn a_problem_in_the_middle_is_undone() {
    let mut wolf = wolf();
    let before = wolf.clone();
    assert!(write(&mut wolf, "", r#"{"name": "x", "pair": [1, 2]}"#).is_err());
    assert_eq!(wolf, before);
    let fault = write(&mut wolf, "mood/hunts/0", "1").unwrap_err();
    assert_eq!(fault.to_string(), "mood: it is `angry` now, not `hunts` (fix: set the whole `hunts` first)");
}

#[test]
fn an_older_save_is_read() {
    let old = br#"{"hp": 7, "shield": 3}"#;
    let (health, notes) = load::<HealthPoints>(old).unwrap();
    assert_eq!((health.now, health.most), (7, 100));
    assert_eq!(notes, [": `HealthPoints` has no `shield`"]);
}

#[test]
fn what_people_write_is_checked_as_a_whole() {
    let fault = parse::<HealthPoints>(&json!({"now": 300, "mst": 3})).unwrap_err().to_string();
    assert!(fault.contains("`HealthPoints` has no `mst`") && fault.contains("300 is out of range"), "{fault}");
    let fault = parse::<HealthPoints>(&json!({})).unwrap_err();
    assert_eq!(fault.cause, "now: is missing");
}

#[test]
fn only_saved_fields_count() {
    let mut health = HealthPoints { now: 1, most: 2, flash: 0., cache: None };
    let before = state_hash(&health);
    health.flash = 1.;
    health.cache = Some(std::time::Instant::now());
    assert_eq!(state_hash(&health), before);
    assert_eq!(health.to_save(), json!({"now": 1, "most": 2}));
    assert_eq!(health.to_value(), json!({"now": 1, "most": 2, "flash": 1.0}));
    assert_eq!(HealthPoints::NAME, "health_points");
}

#[test]
fn changes_are_listed() {
    let (before, mut after) = (wolf(), wolf());
    after.place.x = 3.;
    after.friends[0].name = "fox".into();
    let changes: Vec<_> = diff(&before.to_value(), &after.to_value()).into_iter().map(|c| c.path).collect();
    assert_eq!(changes, ["place", "friends/0/name"]);
}

#[test]
fn types_describe_themselves() {
    let mut shapes = Shapes::default();
    let root = Creature::describe(&mut shapes);
    HealthPoints::describe(&mut shapes);
    let text = shapes.text();
    for line in [
        "// A living thing.",
        "    now: i32 (0 to 100)",
        "    most: i32 = 100",
        "    flash: number = 0.0, not saved",
        "    { moves: [number, number] }",
        "    friends: [Creature, ...] = []",
    ] {
        assert!(text.contains(line), "{line}\n{text}");
    }
    let schema = shapes.json_schema(&root);
    assert_eq!(schema["$ref"], "#/$defs/Creature");
    assert_eq!(schema["$defs"]["HealthPoints"]["required"], json!(["now"]));
    assert_eq!(schema["$defs"]["HealthPoints"]["properties"]["now"]["maximum"], 100.0);
}

#[derive(Reflect)]
struct Pack<T> {
    items: Vec<T>,
}

#[test]
fn a_type_can_be_generic() {
    let mut pack = Pack { items: vec![1u8] };
    write(&mut pack, "items/1", "2").unwrap();
    assert_eq!(pack.items, [1, 2]);
}

/// Rust does not look at `min` when the game takes more health than there was.
#[test]
fn a_save_can_be_loaded_whatever_the_game_did() {
    let dead = HealthPoints { now: -5, most: 200, flash: 0., cache: None };
    assert_eq!(load::<HealthPoints>(&save(&dead)).unwrap(), (dead, vec![]));
    let far = Creature { aim: Vec3::new(f32::NAN, 1e30, 0.), ..wolf() };
    assert_eq!(state_hash(&load::<Creature>(&save(&far)).unwrap().0), state_hash(&far));
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
struct Crew {
    list: Vec<Creature>,
    by_name: BTreeMap<String, Creature>,
    captain: Option<Creature>,
    pet: Creature,
    #[reflect(min = 0, max = 9)]
    rank: f32,
    #[reflect(transient)]
    shout: f32,
    size: u8,
}

#[test]
fn a_refused_value_changes_nothing() {
    let before = Crew { list: vec![wolf()], shout: 7., size: 1, ..Default::default() };
    for (path, text) in [
        ("list/1", r#"{"aim": [3, 0, 0]}"#),
        ("by_name/a", r#"{"aim": [3, 0, 0]}"#),
        ("captain", r#"{"aim": [3, 0, 0]}"#),
        ("list", r#"[{"name": "x"}, {"aim": [3, 0, 0]}]"#),
        ("pet", "null"),
        ("pet/aim/x", "nan"),
        ("rank", "inf"),
        ("rank", "nan"),
        ("shout", "1e300"),
        ("", r#"{"shout": 1, "list": [], "size": 300}"#),
    ] {
        let mut crew = before.clone();
        assert!(write(&mut crew, path, text).is_err(), "{path} = {text}");
        assert_eq!(crew, before, "{path} = {text}");
    }
}

#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Reflect, Key)]
enum Version {
    V1_10,
    V11_0,
}
#[derive(Clone, Debug, PartialEq, Reflect)]
enum Arm {
    #[reflect(was = "gun")]
    Rifle(u8),
    Gun(u8),
}

#[test]
fn names_that_look_alike_stay_apart() {
    let versions: BTreeMap<_, _> = [(Version::V1_10, Version::V11_0), (Version::V11_0, Version::V1_10)].into();
    assert_eq!(load::<BTreeMap<Version, Version>>(&save(&versions)).unwrap().0, versions);
    // One has the name that another one had before.
    let arms = vec![Arm::Rifle(1), Arm::Gun(2)];
    assert_eq!(load::<Vec<Arm>>(&save(&arms)).unwrap().0, arms);
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
struct Runner {
    speed: f32,
    kind: Mood,
    #[reflect(live)]
    velocity: Vec3,
    legs: Vec<Leg>,
    #[reflect(memory)]
    way: Vec<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
struct Leg {
    length: f32,
    #[reflect(memory)]
    since: u32,
}

#[test]
fn what_says_nothing_can_be_left_out() {
    let mut shapes = Shapes::default();
    let shape = Runner::describe(&mut shapes);
    let short = |runner: &Runner| {
        let mut value = runner.to_value();
        let left = shapes.shorten(&shape, &mut value);
        (value, left.defaults, left.memory)
    };
    // What changes by itself is there although it is zero.
    let still = short(&Runner::default());
    assert_eq!(still, (json!({"velocity": [0.0, 0.0, 0.0]}), 4, vec![]));
    let kind = Mood::Angry { at: "fox".into(), level: 1. };
    let legs = vec![Leg::default(), Leg { length: 2., since: 7 }];
    let (value, defaults, memory) = short(&Runner { kind, legs, way: vec![1], ..Runner::default() });
    let expected =
        json!({"kind": {"angry": {"at": "fox"}}, "velocity": [0.0, 0.0, 0.0], "legs": [{}, {"length": 2.0}]});
    // To the letter: the fields that are left keep their order.
    assert_eq!((value.to_string(), defaults), (expected.to_string(), 4));
    assert_eq!(memory, ["legs/1/since", "way"]);
    let marked = shapes.marked(&shape);
    assert_eq!((marked.live, marked.memory), (vec!["velocity".into()], vec!["legs/*/since".into(), "way".into()]));
}

#[test]
fn a_field_that_came_later_leaves_older_hashes_alone() {
    #[derive(Reflect)]
    struct Before {
        speed: f32,
    }
    #[derive(Reflect)]
    struct Now {
        speed: f32,
        #[reflect(added, default = 2)]
        gear: u32,
        #[reflect(added)]
        name: Option<String>,
    }
    let now = |gear, name| state_hash(&Now { speed: 3., gear, name });
    assert_eq!(state_hash(&Before { speed: 3. }), now(2, None));
    let all = [now(2, None), now(0, None), now(2, Some("a".into())), now(3, None)];
    assert!((0..4).all(|a| (0..a).all(|b| all[a] != all[b])), "{all:?}");
}

#[test]
fn a_name_is_meant_whatever_its_capitals() {
    #[derive(Reflect)]
    enum Turn {
        Nobody,
        You,
        TheOther { by: u32 },
    }
    #[derive(Reflect)]
    struct Table {
        turn: Turn,
        last: Option<Box<Turn>>,
        name: String,
    }
    let table = Table { turn: Turn::Nobody, last: None, name: "Nobody".into() };
    let said = |path: &str, text: &str, several| meant(&table, path, text, several);
    assert_eq!(said("turn", "You", false).unwrap().as_deref(), Some("you"));
    assert_eq!(said("last", "TheOther", false).unwrap().as_deref(), Some("the_other"));
    assert_eq!(
        said("turn", r#"{"theOther": {"by": 2}}"#, false).unwrap().as_deref(),
        Some(r#"{"the_other":{"by":2}}"#)
    );
    assert_eq!(said("*", r#"["YOU", "nobody"]"#, true).unwrap(), None);
    assert_eq!(said("turn", r#"["YOU", "nobody"]"#, true).unwrap().as_deref(), Some(r#"["you","nobody"]"#));
    assert_eq!(said("name", "You", false).unwrap(), None);
    let fault = said("last", "Yuo", false).unwrap_err();
    assert!(fault.cause.contains("never `Yuo`") && fault.fix.contains("you"), "{fault}");
}

#[test]
fn a_field_that_came_later_leaves_old_hashes_and_saves_alone() {
    #[derive(Clone, Debug, Default, PartialEq, Reflect)]
    struct Old {
        now: i32,
    }
    #[derive(Clone, Debug, Default, PartialEq, Reflect)]
    struct New {
        now: i32,
        #[reflect(added)]
        pace: f64,
    }
    let (old, mut new) = (Old { now: 3 }, New { now: 3, pace: 0.0 });
    assert_eq!((state_hash(&old), save(&old)), (state_hash(&new), save(&new)));
    assert_eq!(load::<New>(&save(&old)).unwrap(), (new.clone(), Vec::new()));
    // Once it says something it counts like any other.
    new.pace = 1.5;
    assert_ne!(state_hash(&old), state_hash(&new));
    assert_eq!(load::<New>(&save(&new)).unwrap().0, new);
}

/// What a recording of an older version was hashed with must still come out.
#[test]
fn a_field_that_came_later_does_not_count_before_it_is_used() {
    #[derive(Clone, Debug, Default, PartialEq, Reflect)]
    #[reflect(default)]
    struct Old {
        color: u8,
        energy: f32,
    }
    #[derive(Clone, Debug, Default, PartialEq, Reflect)]
    #[reflect(default)]
    struct New {
        color: u8,
        #[reflect(added)]
        picture: Option<String>,
        energy: f32,
        #[reflect(added)]
        turn: f32,
    }
    let old = Old { color: 3, energy: 2. };
    let new = New { color: 3, energy: 2., ..New::default() };
    assert_eq!(state_hash(&old), state_hash(&new));
    assert_eq!(load::<New>(&save(&old)).unwrap().0, new);
    let turned = New { turn: 1., ..new.clone() };
    let shown = New { picture: Some("a".into()), ..new.clone() };
    let hashes = [&new, &turned, &shown].map(|value| state_hash(value));
    assert!(hashes[0] != hashes[1] && hashes[0] != hashes[2] && hashes[1] != hashes[2]);
}

#[test]
fn a_text_alone_can_stand_for_a_field_and_the_whole_can_be_checked() {
    #[derive(Clone, Debug, Default, PartialEq, Reflect)]
    #[reflect(default, text = "like", check = together)]
    struct Wood {
        like: Option<String>,
        shine: f32,
    }
    fn together(wood: &Wood, value: &Value, reader: &mut Reader) {
        if wood.like.is_none() && value.get("shine").is_some() {
            reader.problem("nothing shines", "name a wood");
        }
    }
    let read = |value: Value| {
        let mut reader = Reader::strict();
        (Wood::from_value(&value, &mut reader), reader.take_problems().len())
    };
    let oak = Wood { like: Some("oak".into()), shine: 0. };
    assert_eq!(read(json!("oak")), (Some(oak.clone()), 0));
    assert_eq!(read(json!({"shine": 1})).1, 1);
    assert_eq!(read(json!(3)), (None, 1));
    // It takes the place of all that was there, and an object only changes what it names.
    let mut wood = Wood { like: None, shine: 0.5 };
    let mut reader = Reader::strict();
    wood.set_at(&[], &json!("oak"), &mut reader);
    assert_eq!(wood, oak);
    wood.set_at(&[], &json!({"shine": 1}), &mut reader);
    assert_eq!((wood.like.as_deref(), wood.shine), (Some("oak"), 1.));
    assert!(reader.take_problems().is_empty());

    let mut shapes = Shapes::default();
    let shape = Wood::describe(&mut shapes);
    assert!(shapes.text().contains("// A text alone is its `like`."), "{}", shapes.text());
    assert_eq!(shapes.json_schema(&shape)["$defs"]["Wood"]["anyOf"][0]["type"], "string");
}

#[test]
fn a_field_can_be_written_in_another_way() {
    const KNOTS: Also = Also {
        key: "knots",
        doc: "Two are one metre a second.",
        min: 1.,
        max: 80.,
        read: |n| n * 0.5,
        show: |n| n * 2.,
    };
    #[derive(Clone, Debug, Default, PartialEq, Reflect)]
    #[reflect(default)]
    struct Ship {
        #[reflect(max = 30, also = KNOTS)]
        speed: f32,
        sails: u8,
    }
    let read = |value: Value| {
        let mut reader = Reader::strict();
        (Ship::from_value(&value, &mut reader), reader.take_problems())
    };
    let ship = Ship { speed: 6., sails: 0 };
    assert_eq!(read(json!({"knots": 12})), (Some(ship.clone()), Vec::new()));
    // Both is no number that counts more, but a mistake. So is one outside of what either can be.
    let (none, told) = read(json!({"knots": 12, "speed": 6}));
    assert!(none.is_none() && told.len() == 1 && told[0].cause.contains("`knots`"), "{told:?}");
    for (value, word) in
        [(json!({"knots": 90}), "knots"), (json!({"knots": 70}), "speed"), (json!({"knot": 1}), "knots")]
    {
        let (_, told) = read(value);
        assert!(told.len() == 1 && format!("{:?}", told[0]).contains(word), "{told:?}");
    }

    // Whoever changes it by a path has both as well, and the other field stays as it is.
    let mut other = Ship { speed: 1., sails: 3 };
    write(&mut other, "knots", "12").unwrap();
    assert_eq!(other, Ship { speed: 6., sails: 3 });
    assert_eq!(find(&other, "knots").unwrap()[0].1, json!(12.0));
    let mut reader = Reader::strict();
    other.set_at(&[], &json!({"knots": 4, "sails": 1}), &mut reader);
    assert_eq!(other, Ship { speed: 2., sails: 1 });
    other.set_at(&[], &json!({"knots": 4, "speed": 9}), &mut reader);
    assert_eq!((other.speed, reader.take_problems().len()), (2., 1));

    // It is no second value: saves and hashes are those of a ship without it.
    #[derive(Clone, Debug, Default, PartialEq, Reflect)]
    #[reflect(default)]
    struct Plain {
        speed: f32,
        sails: u8,
    }
    let plain = Plain { speed: 6., sails: 0 };
    assert_eq!((state_hash(&ship), save(&ship)), (state_hash(&plain), save(&plain)));
    assert_eq!(
        [ship.other_name("speed"), ship.other_name("knots"), ship.other_name("sails")],
        [Some("knots"), Some("speed"), None]
    );
    let mut shapes = Shapes::default();
    let shape = Ship::describe(&mut shapes);
    let text = shapes.text();
    assert!(text.contains("Two are one metre a second.") && text.contains("instead of `speed`"), "{text}");
    assert_eq!(shapes.json_schema(&shape)["$defs"]["Ship"]["properties"]["knots"]["maximum"], 80.0);
}
