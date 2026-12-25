//! White pictures in any colour, for an interface and for all that is drawn on a canvas. In a world they are sprites:
//! `sprite = { image = "sprites/icons.webp", frame = "sword" }`.
use agentengine_game::canvas::{Canvas, Image};
use agentengine_game::prelude::*;

/// All names, as they lie in the file: ten in a row.
#[rustfmt::skip]
pub const NAMES: [&str; 105] = [
    "sword", "shield", "heart", "heart-broken", "bow", "fire", "skull", "potion", "potion-half", "potion-empty",
    "move", "right", "swap", "again", "clockwise", "back", "curve", "crown", "crown-round", "laurel", "book",
    "book-open", "camp", "pouch", "hourglass", "lock", "lock-open", "puzzle", "boom", "dollar", "flag", "pennant",
    "apple", "iron", "log", "planks", "wheat", "wood", "house", "church", "farm", "gate", "tower", "wall",
    "watchtower", "person", "pawn", "pawns", "hand", "hand-card", "hand-coin", "token", "tokens", "card", "card-add",
    "card-remove", "cards", "deck", "shuffle", "draw", "discard", "dice", "die", "die-1", "die-2", "die-3", "die-4",
    "die-5", "die-6", "clubs", "diamonds", "spades", "king", "queen", "rook", "bishop", "knight", "hexagon",
    "hexagon-line", "notes", "bolt", "coin", "star", "drop", "leaf", "snow", "sun", "moon", "target", "key", "gem",
    "eye", "axe", "wand", "scroll", "check", "cross", "plus", "minus", "boot", "armour", "ring", "hammer", "note",
    "menu",
];
const FILE: &str = "sprites/icons.webp";
const SIDE: f32 = 96.;
const RIM: f64 = 2. / 96.;

/// Draw one, for example in `ui.canvas(..)`. A name that is not there draws nothing.
pub fn draw(canvas: &mut Canvas, name: &str, rect: Rect2, tint: Color) {
    let Some(index) = NAMES.iter().position(|known| *known == name) else { return };
    let place = Vec2::new((index % 10) as f32, (index / 10) as f32) * f64::from(SIDE);
    // Without the outermost pixels: drawn small, a picture would show a little of the one beside it.
    let rect = Rect2::new(rect.position + rect.size * RIM, rect.size * (1. - RIM * 2.));
    let source = Rect2::new(place + Vec2::splat(SIDE) * RIM, Vec2::splat(SIDE) * (1. - RIM * 2.));
    canvas.draw_texture_rect_region(&Image::new(FILE, 1, 1), rect, source, tint, false, true);
}

/// One in an interface: `icons::show(ui, "coin", 24., Color::hex(0xffd75eff))`.
pub fn show(ui: &mut Ui, name: &str, size: f32, tint: Color) {
    ui.canvas(size, size, |canvas, size| draw(canvas, name, Rect2::new(Vec2::ZERO, size), tint));
}
