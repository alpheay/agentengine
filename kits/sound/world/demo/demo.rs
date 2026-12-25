//! A room with things to open, take, break and work with. Click on them.
#[allow(clippy::duplicate_mod)] // Several pieces share it.
mod board;

pub use board::Demo;
use board::Thing;

const SCENE: &str = "sound/world";
/// Particles that go with a sound.
const EFFECTS: &[(&str, &str)] = &[
    ("splash", "splash"),
    ("crate-break", "dust"),
    ("pot-break", "dust"),
    ("dig", "dust"),
    ("mine", "sparks"),
    ("hammer", "sparks"),
    ("power", "magic"),
    ("stone-push", "dust"),
];

const fn thing(group: &'static str, entity: &'static str, top: f64, sounds: &'static [&'static str]) -> Thing {
    Thing { group, entity, top, sounds }
}

const THINGS: &[Thing] = &[
    thing("Doors", "door", 2.3, &["door-open", "door-close", "door-creak", "door-locked", "door-unlock"]),
    thing("Doors", "gate", 2.3, &["gate-open", "gate-close"]),
    thing("Doors", "slide", 2.3, &["slide-open", "slide-close"]),
    thing("Doors", "chest", 1.1, &["chest-open", "chest-close"]),
    thing("On the wall", "lever", 0.4, &["lever"]),
    thing("On the wall", "switch", 0.3, &["switch"]),
    thing("On the wall", "button", 0.3, &["button"]),
    thing("On the wall", "clock", 0.4, &["clock"]),
    thing("To take and use", "coins", 0.4, &["coin", "coins"]),
    thing("To take and use", "gem", 0.4, &["gem"]),
    thing("To take and use", "star", 0.4, &["power"]),
    thing("To take and use", "bag", 0.4, &["pick-up", "put-down"]),
    thing("To take and use", "keys", 0.2, &["keys"]),
    thing("To take and use", "bottle", 0.6, &["cork", "drink"]),
    thing("To take and use", "bread", 0.3, &["eat"]),
    thing("To take and use", "map", 0.2, &["map-open", "page"]),
    thing("To take and use", "book", 0.2, &["book-open", "book-close"]),
    thing("To fall, push and break", "sack", 0.7, &["thud"]),
    thing("To fall, push and break", "plank", 0.4, &["thud-wood"]),
    thing("To fall, push and break", "bucket", 0.6, &["thud-metal"]),
    thing("To fall, push and break", "boulder", 0.7, &["thud-stone"]),
    thing("To fall, push and break", "crate", 0.9, &["crate-break", "wood-push"]),
    thing("To fall, push and break", "pot", 0.8, &["pot-break"]),
    thing("To fall, push and break", "window", 0.6, &["glass-break"]),
    thing("To fall, push and break", "block", 0.9, &["stone-push", "rumble"]),
    thing("To fall, push and break", "tub", 0.8, &["splash"]),
    thing("To work", "stump", 1.4, &["chop"]),
    thing("To work", "heap", 1.5, &["dig"]),
    thing("To work", "ore", 1.4, &["mine"]),
    thing("To work", "anvil", 1.1, &["hammer"]),
    thing("To work", "sawhorse", 1.1, &["saw"]),
    thing("To play", "dice", 0.3, &["dice"]),
    thing("To play", "cup", 0.4, &["dice-shake"]),
    thing("To play", "cards", 0.2, &["card"]),
    thing("To play", "deck", 0.2, &["cards"]),
    thing("To play", "chips", 0.3, &["chip", "chips"]),
    thing("To play", "pawn", 0.4, &["piece"]),
];
