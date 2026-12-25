//! A range with all that shoots, bursts and is cast. Click on the things.
#[allow(clippy::duplicate_mod)] // Several pieces share it.
#[path = "../../world/demo/board.rs"]
mod board;

pub use board::Demo;
use board::Thing;

const SCENE: &str = "sound/shots";
/// Particles that go with a sound.
const EFFECTS: &[(&str, &str)] = &[
    ("shoot", "muzzle_flash"),
    ("rifle", "muzzle_flash"),
    ("shotgun", "muzzle_flash"),
    ("smg", "muzzle_flash"),
    ("bullet-metal", "sparks"),
    ("ricochet", "sparks"),
    ("bullet-stone", "dust"),
    ("bullet-dirt", "dust"),
    ("laser-hit", "sparks"),
    ("explosion", "explosion"),
    ("explosion-small", "explosion"),
    ("explosion-far", "explosion"),
    ("fireball-hit", "explosion"),
    ("spell", "magic"),
    ("spell-hit", "magic"),
    ("heal", "healing"),
    ("summon", "magic"),
];

const fn thing(group: &'static str, entity: &'static str, top: f64, sounds: &'static [&'static str]) -> Thing {
    Thing { group, entity, top, sounds }
}

const THINGS: &[Thing] = &[
    thing("Bow", "bow", 1.9, &["bow-draw", "bow-shoot"]),
    thing("Bow", "straw", 1.7, &["arrow-fly", "arrow-hit"]),
    thing("Guns", "pistol", 0.4, &["shoot", "gun-cock", "gun-empty"]),
    thing("Guns", "rifle", 0.4, &["rifle"]),
    thing("Guns", "shotgun", 0.4, &["shotgun"]),
    thing("Guns", "smg", 0.4, &["smg"]),
    thing("Guns", "magazine", 0.3, &["magazine-out", "magazine-in", "reload", "shell"]),
    thing("What they hit", "stone", 1.3, &["bullet-stone"]),
    thing("What they hit", "wood", 1.5, &["bullet-wood"]),
    thing("What they hit", "metal", 1.5, &["bullet-metal", "ricochet"]),
    thing("What they hit", "dirt", 0.6, &["bullet-dirt"]),
    thing("Light and fire", "blaster", 0.4, &["laser"]),
    thing("Light and fire", "beam-rifle", 0.4, &["laser-heavy"]),
    thing("Light and fire", "wall-hole", 1.6, &["laser-hit"]),
    thing("Light and fire", "barrel", 1.2, &["explosion"]),
    thing("Light and fire", "grenade", 0.5, &["explosion-small"]),
    thing("Light and fire", "far", 2.2, &["explosion-far"]),
    thing("Light and fire", "rocket", 1.9, &["rocket"]),
    thing("Magic", "fire", 1.4, &["fireball", "fireball-hit"]),
    thing("Magic", "frost", 1.4, &["ice"]),
    thing("Magic", "spark", 1.5, &["lightning"]),
    thing("Magic", "orb", 1.4, &["spell", "spell-hit"]),
    thing("Magic", "life", 1.4, &["heal"]),
    thing("Magic", "circle", 0.6, &["summon"]),
];
