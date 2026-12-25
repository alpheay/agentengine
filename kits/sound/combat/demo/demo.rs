//! A yard with all that is heard in a fight. Click on the things.
#[allow(clippy::duplicate_mod)] // Several pieces share it.
#[path = "../../world/demo/board.rs"]
mod board;

pub use board::Demo;
use board::Thing;

const SCENE: &str = "sound/combat";
/// Particles that go with a sound.
const EFFECTS: &[(&str, &str)] =
    &[("clash", "sparks"), ("parry", "sparks"), ("block", "sparks"), ("body-fall", "dust")];

const fn thing(group: &'static str, entity: &'static str, top: f64, sounds: &'static [&'static str]) -> Thing {
    Thing { group, entity, top, sounds }
}

const THINGS: &[Thing] = &[
    thing("Weapons", "swords", 2., &["swing", "clash", "parry"]),
    thing("Weapons", "sheath", 1., &["draw", "sheathe"]),
    thing("Weapons", "axe", 1.4, &["swing-heavy", "whoosh"]),
    thing("What they do", "straw-man", 1.9, &["hit", "hit-heavy", "slash", "stab"]),
    thing("What they do", "bag", 2., &["punch", "kick"]),
    thing("What they do", "mat", 0.5, &["body-fall", "roll"]),
    thing("What protects", "shield", 1.2, &["block"]),
    thing("What protects", "wooden-shield", 1.2, &["block-wood"]),
    thing("What protects", "armour", 2., &["armour"]),
    thing("What protects", "cloak", 1.4, &["cloth"]),
    thing("Voices", "man", 1.8, &["man-strike", "man-hurt", "man-jump", "man-die"]),
    thing("Voices", "woman", 1.7, &["woman-strike", "woman-hurt", "woman-jump", "woman-die"]),
    thing("Voices", "brute", 2.4, &["brute-strike", "brute-hurt", "brute-die"]),
    thing("Voices", "bones", 0.6, &["bones-hurt", "bones-die"]),
];
