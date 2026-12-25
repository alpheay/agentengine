//! Cards with a picture, a name, a text and numbers, and the piles they lie in: a deck, a hand like a fan, a row on the
//! table. A game moves cards from pile to pile, which is done at once. In [`step`] their pictures glide after it, turn
//! over, and make room for each other.
//!
//! The same cards can be painted on a canvas, over any world or in a widget: [`paint`], [`Fan`], [`hand`] and [`one`].
use super::icons;
use agentengine_game::canvas::{Align, Canvas, Image};
use agentengine_game::fonts;
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use agentengine_game::sprite::{Frame, TextAlign};

/// What is on a card. It is 1 unit wide and 1.4 high, times the `size` of its pile.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Card {
    pub name: String,
    pub text: String,
    /// Below, such as `Spell`. Without it there is no plate for it.
    pub kind: String,
    /// The numbers in blue above, in red and in green below. Without one its stone is not there either.
    pub cost: Option<i32>,
    pub strikes: Option<i32>,
    pub lives: Option<i32>,
    /// An image below `assets`, and which `frame` of it, such as `sprites/icons.webp` and `sword`.
    pub picture: String,
    pub frame: String,
    pub tint: Color,
    /// How high the picture is, in widths of the card. The ring around it is 0.75 wide.
    pub picture_size: f32,
    /// Behind the picture.
    pub ground: Color,
    /// `gold`, `green`, `violet`, `red`, `blue`, or `silver`, which takes the colour `dye`.
    pub body: String,
    pub dye: Color,
    /// How rare it is: `emerald`, `amber`, `ruby`, `sun`, `amethyst`, `diamond`, `star`, `nova`, or nothing.
    pub gem: String,
    /// `back`, `back-gold`, `back-green` or `back-violet`.
    pub back: String,
    /// A light around it, such as for a card that can be played now. Its alpha says how strong.
    pub glow: Color,
    #[reflect(memory)]
    pub way: Way,
}

impl Default for Card {
    fn default() -> Self {
        Self {
            name: String::new(),
            text: String::new(),
            kind: String::new(),
            cost: None,
            strikes: None,
            lives: None,
            picture: String::new(),
            frame: String::new(),
            tint: Color::WHITE,
            picture_size: 0.5,
            ground: Color::hex(0x5b7fa6ff),
            body: "gold".into(),
            dye: Color::WHITE,
            gem: String::new(),
            back: "back".into(),
            glow: Color::hex(0xffffff00),
            way: Way::default(),
        }
    }
}

/// How the picture of a card moves. The game needs none of it.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Way {
    pub at: Vec2,
    pub degrees: f32,
    pub size: f32,
    /// 0 shows its back, and 1 its face.
    pub turned: f32,
    pub placed: bool,
    /// Ticks until it begins to move, so that several cards go one after another.
    pub wait: u32,
    pub moves: bool,
    /// Where its parts are among those of all others.
    pub rank: i32,
    /// What its parts show: none yet, its back or its face.
    pub shown: Option<bool>,
    /// A push that fades, see [`nudge`].
    pub push: Vec2,
}

/// Cards that lie together. The last one of `cards` is on top, and in a hand on the right.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Pile {
    pub cards: Vec<Entity>,
    pub form: Form,
    /// Whether one sees the faces.
    pub open: bool,
    /// How wide a card in it is, in units of the world.
    #[reflect(min = 0.01)]
    pub size: f32,
    /// A fan and a row are not wider than this. With more cards these cover each other.
    pub wide: f32,
    /// How much larger a card is that the player looks at, and how far it comes up, in widths of a card.
    pub grows: f32,
    pub rises: f32,
    /// Its cards are in front of those of a pile with a lower one.
    pub layer: i32,
}

impl Default for Pile {
    fn default() -> Self {
        Self { cards: Vec::new(), form: Form::Stack, open: false, size: 1., wide: 8., grows: 1., rises: 0., layer: 20 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Form {
    /// On each other, such as a deck.
    #[default]
    Stack,
    /// Beside each other in an arc, such as a hand.
    Fan,
    /// Beside each other in a line, such as on a table.
    Row,
}

/// What the player does with cards right now. The first one in the world counts, and [`settle`] makes one.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
#[component(name = "card_hand")]
pub struct Hold {
    /// It comes up and is larger, and the others make room.
    pub over: Option<Entity>,
    /// It follows the pointer.
    pub held: Option<Entity>,
    pub pointer: Vec2,
}

/// What was seen in this tick, for sounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Event {
    /// A card has left its place.
    Slides(Entity),
    /// It is where it belongs.
    Lies(Entity),
}

pub fn types(types: &mut Types) {
    types.add::<Card>().add::<Pile>().add::<Hold>();
}

/// Half of a card.
const HALF: Vec2 = Vec2::new(0.5, 0.7);
const SHEET: &str = "sprites/cards/cards.webp";

/// Gives each card its parts, and puts it where it belongs at once. Call it when the world is new. Cards that a game makes
/// later get theirs in [`step`].
pub fn settle(world: &mut World) {
    if world.first::<Hold>().is_none() {
        let hold = world.spawn("card-hold");
        world.insert(hold, Hold::default());
    }
    let places = places(world);
    for (card, place) in places {
        if let Some(one) = world.get_mut::<Card>(card) {
            let way = &mut one.way;
            (way.at, way.degrees, way.size) = (place.at, place.degrees, place.size);
            (way.turned, way.rank, way.placed) = (if place.open { 1. } else { 0. }, place.rank, true);
        }
        show(world, card, place.layer);
    }
}

/// A new card, in no pile yet. It appears at a place, such as where an enemy has dropped it.
pub fn make(world: &mut World, card: Card, at: Vec2) -> Entity {
    let entity = world.spawn("card");
    let way = Way { at, size: 0.2, turned: 1., placed: true, ..Way::default() };
    world.with(entity, Transform2::at(at)).with(entity, Card { way, ..card });
    entity
}

/// Into a pile, on top or to the right, out of any other one.
pub fn give(world: &mut World, card: Entity, to: Entity) {
    take(world, card);
    let waits = |world: &World, one: &Entity| world.get::<Card>(*one).map_or(0, |card| card.way.wait);
    let last = world.get::<Pile>(to).and_then(|pile| pile.cards.iter().map(|one| waits(world, one)).max()).unwrap_or(0);
    let Some(pile) = world.get_mut::<Pile>(to) else { return };
    pile.cards.push(card);
    if let Some(card) = world.get_mut::<Card>(card) {
        // One after another, if several are dealt in one tick.
        const APART: u32 = 7;
        card.way.wait = if last > 0 { last + APART } else { 1 };
    }
}
/// Out of its pile. It stays where it is until it gets into another, or is despawned.
pub fn take(world: &mut World, card: Entity) {
    world.each::<&mut Pile>(|_, pile| pile.cards.retain(|one| *one != card));
    world.each::<&mut Hold>(|_, hold| {
        for one in [&mut hold.over, &mut hold.held] {
            *one = one.filter(|one| *one != card);
        }
    });
}
/// The upper card of a pile into another one. `None` if it has none.
pub fn draw(world: &mut World, from: Entity, to: Entity) -> Option<Entity> {
    let card = world.get::<Pile>(from)?.cards.last().copied()?;
    give(world, card, to);
    Some(card)
}
/// All of a pile into another one, such as the discarded cards back into the deck.
pub fn pour(world: &mut World, from: Entity, to: Entity) {
    while draw(world, from, to).is_some() {}
}
pub fn shuffle(world: &mut World, random: &mut Random, pile: Entity) {
    if let Some(pile) = world.get_mut::<Pile>(pile) {
        random.shuffle(&mut pile.cards);
    }
}
/// The cards of a pile.
pub fn cards(world: &World, pile: Entity) -> Vec<Entity> {
    world.get::<Pile>(pile).map_or(Vec::new(), |pile| pile.cards.clone())
}
/// The pile of a card.
pub fn pile_of(world: &World, card: Entity) -> Option<Entity> {
    world.all::<Pile>().find(|(_, pile)| pile.cards.contains(&card)).map(|(entity, _)| entity)
}
/// A push that its picture takes, and comes back from: `nudge(world, card, Vec2::new(0., 0.4))` for a blow upwards.
pub fn nudge(world: &mut World, card: Entity, by: Vec2) {
    if let Some(card) = world.get_mut::<Card>(card) {
        card.way.push = by;
    }
}

/// The card at a place, such as `input.pointer2()`: what is in front counts. The one that has come up in a hand keeps
/// the place below it, so that it does not flicker.
pub fn at(world: &World, place: Vec2) -> Option<Entity> {
    let over = world.first::<Hold>().and_then(|(_, hold)| hold.over);
    let mut found: Option<(i32, Entity)> = None;
    for (_, pile) in world.all::<Pile>() {
        for entity in &pile.cards {
            let Some(card) = world.get::<Card>(*entity) else { continue };
            let way = &card.way;
            let mut half = HALF * f64::from(way.size);
            let mut middle = way.at;
            let is_over = over == Some(*entity);
            if is_over && pile.rises > 0. {
                let more = pile.rises * pile.size * 0.5;
                (middle.y, half.y) = (middle.y - more, half.y + more);
            }
            let off = (place - middle).rotated(f64::from(-way.degrees).to_radians()).abs();
            if off.x > half.x || off.y > half.y {
                continue;
            }
            let rank = if is_over { i32::MAX } else { way.rank };
            if found.is_none_or(|(known, _)| rank >= known) {
                found = Some((rank, *entity));
            }
        }
    }
    found.map(|(_, card)| card)
}

/// Whether cards are still on their way, so that a game can wait.
pub fn is_moving(world: &World) -> bool {
    world.all::<Card>().any(|(_, card)| card.way.moves || card.way.wait > 0)
}

/// Where a card is among those beside it, from the middle of all: to the right, up, and turned by so many degrees.
fn beside(form: Form, [size, wide, grows]: [f32; 3], count: usize, number: usize, over: Option<usize>) -> (Vec2, f32) {
    let t = number as f32 - (count as f32 - 1.) * 0.5;
    // A row has gaps, and the cards of a fan cover each other.
    let usual = if form == Form::Row { 1.12 } else { 0.86 };
    let apart = (size * usual).min((wide - size) / (count.max(2) - 1) as f32);
    let bend = if form == Form::Fan { 4.6_f32.min(26. / count.max(1) as f32) } else { 0. };
    let mut x = t * apart;
    let mut degrees = -t * bend;
    // The others make room for the one that has come up.
    if let Some(over) = over.filter(|over| *over != number && form == Form::Fan) {
        let far = number as f32 - over as f32;
        x += far.signum() * size * (grows - 1.).max(0.) * 0.55 / far.abs().sqrt();
    }
    let turn = f64::from(degrees).to_radians();
    // Along a wide circle.
    let low = (real::cos(turn) as f32 - 1.) * size * 9.;
    if over == Some(number) && form == Form::Fan {
        degrees = 0.;
    }
    (Vec2::new(x, low), degrees)
}

/// Where a card belongs.
struct Place {
    at: Vec2,
    degrees: f32,
    size: f32,
    open: bool,
    rank: i32,
    layer: i32,
}

/// So many layers of parts a card has.
const PARTS: i32 = 24;

fn places(world: &World) -> Vec<(Entity, Place)> {
    let hold = world.first::<Hold>().map(|(_, hold)| hold.clone()).unwrap_or_default();
    let mut all = Vec::new();
    let mut piles: Vec<(Entity, &Pile)> = world.all::<Pile>().collect();
    piles.sort_by_key(|(_, pile)| pile.layer);
    let front = piles.last().map_or(0, |(_, pile)| pile.layer);
    let mut rank = 0;
    for (entity, pile) in piles {
        let corner = world.get::<Transform2>(entity).copied().unwrap_or_default();
        let count = pile.cards.len();
        // The held one has left its gap already.
        let over = hold.over.or(hold.held).and_then(|over| pile.cards.iter().position(|card| *card == over));
        for (number, card) in pile.cards.iter().enumerate() {
            rank += 1;
            let mut place = Place {
                at: corner.position,
                degrees: corner.degrees,
                size: pile.size,
                open: pile.open,
                rank,
                layer: pile.layer,
            };
            match pile.form {
                Form::Stack => {
                    // A thicker pile looks thicker.
                    let up = number.min(14) as f32 * 0.012 * pile.size;
                    place.at += Vec2::new(-up * 0.3, up);
                }
                Form::Fan | Form::Row => {
                    let sizes = [pile.size, pile.wide, pile.grows];
                    let (off, degrees) = beside(pile.form, sizes, count, number, over);
                    place.at += off;
                    place.degrees += degrees;
                }
            }
            // On its way it is in front of all that lie.
            if world.get::<Card>(*card).is_some_and(|card| card.way.moves) {
                (place.rank, place.layer) = (rank + 50_000, front);
            }
            if hold.over == Some(*card) && hold.held != Some(*card) {
                place.size *= pile.grows;
                if pile.rises > 0. {
                    place.at.y = corner.position.y + pile.rises * pile.size;
                }
                place.rank += 100_000;
            }
            if hold.held == Some(*card) {
                (place.at, place.degrees) = (hold.pointer, 0.);
                place.size *= 1. + (pile.grows - 1.) * 0.3;
                place.rank += 200_000;
            }
            all.push((*card, place));
        }
    }
    all
}

/// One tick of all cards.
pub fn step<C>(world: &mut World, step: &mut Step<C>) -> Vec<Event> {
    let mut told = Vec::new();
    if step.is_frozen(world) {
        return told;
    }
    if world.first::<Hold>().is_none() {
        settle(world);
    }
    let hold = world.first::<Hold>().map(|(_, hold)| hold.clone()).unwrap_or_default();
    for (entity, place) in places(world) {
        let Some(card) = world.get_mut::<Card>(entity) else { continue };
        let way = &mut card.way;
        if !way.placed {
            (way.at, way.size, way.placed) = (place.at, place.size * 0.5, true);
        }
        if way.wait > 0 {
            way.wait -= 1;
            if way.wait > 0 {
                continue;
            }
            way.moves = true;
            told.push(Event::Slides(entity));
        }
        // Fast at first, and then slower and slower. What is held keeps close to the pointer.
        let part = if hold.held == Some(entity) { 0.45 } else { 0.17 };
        let far = place.at - way.at;
        way.push *= 0.8;
        way.at += far * part + way.push * 0.25;
        // A card that goes fast leans to where it goes.
        let lean =
            if way.moves || hold.held == Some(entity) { (far.x / place.size * -5.).clamp(-14., 14.) } else { 0. };
        way.degrees += (place.degrees + lean - way.degrees) * part as f32;
        way.size += (place.size - way.size) * part as f32;
        let open = if place.open { 1. } else { 0. };
        way.turned += (open - way.turned).clamp(-0.075, 0.075);
        way.rank = place.rank;
        if far.length() < f64::from(place.size) * 0.02 {
            if way.moves {
                way.moves = false;
                told.push(Event::Lies(entity));
            }
        } else if far.length() > f64::from(place.size) * 0.5 && hold.over != Some(entity) && hold.held != Some(entity) {
            way.moves = true;
        }
        show(world, entity, place.layer);
    }
    // Cards outside of all piles stay, but may be new.
    for entity in world.having::<&Card>() {
        if world.get::<Card>(entity).is_some_and(|card| card.way.shown.is_none()) {
            show(world, entity, 20);
        }
    }
    told
}

/// One part of a card.
enum Part<'a> {
    Picture { frame: &'a str, tint: Color },
    Own { image: &'a str, frame: &'a str, tint: Color, high: f32 },
    Text { text: String, size: f32, color: Color, wrap: f32, edge: f32 },
}

/// How wide a line is with letters of the size 1.
fn long(text: &str) -> f32 {
    let letter = |c: char| match c {
        'i' | 'l' | 'j' | '.' | ',' | ':' | '\'' | '!' | 'I' | '|' => 0.27,
        't' | 'f' | 'r' | ' ' | '(' | ')' | '-' => 0.37,
        'm' | 'w' | 'M' | 'W' | '%' | '@' => 0.9,
        'A'..='Z' => 0.7,
        '0'..='9' => 0.64,
        _ => 0.6,
    };
    text.chars().map(letter).sum()
}
/// The name on the ribbon, and any other line, gets smaller until it fits.
fn fits(text: &str, size: f32, wide: f32) -> f32 {
    size.min(wide / long(text).max(0.1))
}
/// Broken between words.
fn lines(text: &str, size: f32, wide: f32) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for (number, line) in text.lines().enumerate() {
        for (first, word) in line.split_whitespace().enumerate() {
            match all.last_mut() {
                Some(last) if first > 0 && (long(last) + long(word) + 0.3) * size <= wide => {
                    last.push(' ');
                    last.push_str(word);
                }
                _ => all.push(word.into()),
            }
        }
        if all.len() <= number {
            all.push(String::new());
        }
    }
    all
}
/// The plate for the text, inside of its edge.
const PLATE: Vec2 = Vec2::new(0.68, 0.46);
/// From one line to the next, in sizes of the letters.
const LINE: f32 = 1.21;
/// The largest letters with which a text still fits on its plate.
fn most(text: &str) -> f32 {
    let mut size = 0.108;
    let fits = |size: f32| {
        let all = lines(text, size, PLATE.x);
        all.len() as f32 * size * LINE <= PLATE.y && all.iter().all(|line| long(line) * size <= PLATE.x)
    };
    while size > 0.05 && !fits(size) {
        size -= 0.002;
    }
    size
}

impl Card {
    /// The parts of its face from back to front: a name, where it is, and what.
    fn face(&self) -> Vec<(&'static str, Vec2, Part<'_>)> {
        const DARK: Color = Color::rgb(0.62, 0.66, 0.74);
        let white = Color::WHITE;
        let part = |frame| Part::Picture { frame, tint: white };
        let mut all = vec![
            ("body", Vec2::ZERO, Part::Picture { frame: &self.body, tint: self.dye }),
            ("ground", Vec2::new(0., 0.17), Part::Picture { frame: "ground", tint: self.ground }),
        ];
        if !self.picture.is_empty() {
            let (image, frame, tint) = (&*self.picture, &*self.frame, self.tint);
            all.push(("picture", Vec2::new(0., 0.15), Part::Own { image, frame, tint, high: self.picture_size }));
        }
        all.push(("ring", Vec2::new(0., 0.155), part("ring")));
        all.push(("plate", Vec2::new(0., -0.40), Part::Picture { frame: "plate", tint: DARK }));
        if !self.kind.is_empty() {
            all.push(("kind-plate", Vec2::new(0., -0.70), Part::Picture { frame: "kind", tint: DARK }));
        }
        all.push(("ribbon", Vec2::new(0., 0.505), Part::Picture { frame: "ribbon", tint: DARK }));
        if !self.gem.is_empty() {
            all.push(("gem", Vec2::new(0., -0.135), Part::Picture { frame: gem(&self.gem), tint: white }));
        }
        let line = |text: &str, size: f32, wide: f32| Part::Text {
            text: text.into(),
            size: fits(text, size, wide),
            color: white,
            wrap: 0.,
            edge: 0.014,
        };
        // The stone with the cost covers the beginning of the ribbon.
        let (x, wide) = if self.cost.is_some() { (0.045, 0.68) } else { (0.01, 0.76) };
        all.push(("name", Vec2::new(x, 0.527), line(&self.name, 0.125, wide)));
        if !self.kind.is_empty() {
            all.push(("kind", Vec2::new(0., -0.70), line(&self.kind, 0.1, 0.46)));
        }
        let size = most(&self.text);
        let text = lines(&self.text, size, PLATE.x).join("\n");
        let text = Part::Text { text, size, color: Color::hex(0xeef2f8ff), wrap: 0., edge: 0. };
        all.push(("text", Vec2::new(0., -0.385), text));
        let stones = [
            ("cost", "drop-blue", Vec2::new(-0.43, 0.63), self.cost),
            ("strikes", "drop-red", Vec2::new(-0.43, -0.60), self.strikes),
            ("lives", "drop-green", Vec2::new(0.43, -0.60), self.lives),
        ];
        for (name, frame, at, number) in stones {
            let Some(number) = number else { continue };
            let below = match name {
                "cost" => "cost-stone",
                "strikes" => "strikes-stone",
                _ => "lives-stone",
            };
            all.push((below, at, part(frame)));
            all.push((name, at, line(&number.to_string(), 0.20, 0.26)));
        }
        all
    }
}

fn gem(name: &str) -> &'static str {
    match name {
        "emerald" => "gem-emerald",
        "amber" => "gem-amber",
        "ruby" => "gem-ruby",
        "sun" => "gem-sun",
        "amethyst" => "gem-amethyst",
        "star" => "gem-star",
        "nova" => "gem-nova",
        _ => "gem-diamond",
    }
}

/// Behind every card.
fn below(glow: Color) -> [(&'static str, Vec2, Part<'static>); 2] {
    [
        ("shadow", Vec2::new(0.03, -0.06), Part::Picture { frame: "shadow", tint: Color::hex(0x00000070) }),
        ("glow", Vec2::ZERO, Part::Picture { frame: "glow", tint: glow }),
    ]
}
/// How much larger a part is than its picture. The shadow is stored half as large.
fn stretch(name: &str) -> f32 {
    if name == "shadow" { 2. } else { 1. }
}

/// Puts the parts of a card where they are seen.
fn show(world: &mut World, entity: Entity, layer: i32) {
    let Some(card) = world.get::<Card>(entity).cloned() else { return };
    let way = &card.way;
    let open = way.turned >= 0.5;
    // Turning, it gets narrow, and a little larger, because it comes nearer.
    let turn = f64::from(way.turned) * std::f64::consts::PI;
    let narrow = (real::cos(turn).abs() as f32).max(0.02);
    let near = 1. + 0.10 * real::sin(turn) as f32;
    let place = Transform2 {
        position: way.at,
        degrees: way.degrees,
        scale: Vec2::new(way.size * narrow * near, way.size * near),
    };
    world.insert(entity, place);

    let children: Vec<(String, Entity)> = world.children(entity).iter().map(|one| (world.label(*one), *one)).collect();
    let mut left: Vec<(String, Entity)> =
        children.into_iter().map(|(name, one)| (name.rsplit('.').next().unwrap_or_default().to_owned(), one)).collect();
    let back = [("back", Vec2::ZERO, Part::Picture { frame: &card.back, tint: Color::WHITE })];
    let mut parts = Vec::from(below(card.glow));
    if open {
        parts.extend(card.face());
    } else {
        parts.extend(back);
    }
    let base = (way.rank * PARTS) as f32;
    for (number, (name, at, part)) in parts.into_iter().enumerate() {
        let known = left.iter().position(|(known, _)| known == name).map(|index| left.swap_remove(index).1);
        let one = known.unwrap_or_else(|| {
            let one = world.spawn(name);
            let _ = world.attach(one, Some(entity));
            world.insert(one, Transform2::at(at));
            one
        });
        let order = base + number as f32;
        match part {
            Part::Picture { frame, tint } => {
                picture(world, one, SHEET, frame, tint, 0.);
                if let Some(sprite) = world.get_mut::<Sprite>(one) {
                    (sprite.layer, sprite.order, sprite.stretch) = (layer, order, Vec2::splat(stretch(name)));
                    sprite.visible = tint.a > 0.004;
                }
            }
            Part::Own { image, frame, tint, high } => {
                picture(world, one, image, frame, tint, high);
                if let Some(sprite) = world.get_mut::<Sprite>(one) {
                    (sprite.layer, sprite.order) = (layer, order);
                    // The sheet of a figure has its feet there.
                    sprite.pivot = Some(Vec2::splat(0.5));
                }
            }
            Part::Text { text, size, color, wrap, edge } => {
                let mut new = Text2::new(text, size).layer(layer);
                (new.color, new.wrap, new.align, new.order) = (color, wrap, TextAlign::Center, order);
                (new.outline, new.outline_width) = (Color::hex(0x10141ccc), edge);
                if world.get::<Text2>(one) != Some(&new) {
                    world.insert(one, new);
                }
            }
        }
    }
    for (_, one) in left {
        world.despawn(one);
    }
    if let Some(card) = world.get_mut::<Card>(entity) {
        card.way.shown = Some(open);
    }
}

fn picture(world: &mut World, one: Entity, image: &str, frame: &str, tint: Color, high: f32) {
    let frame: Frame = if frame.is_empty() { 0.into() } else { frame.into() };
    if !world.get::<Sprite>(one).is_some_and(|sprite| sprite.image == image && sprite.frame == frame) {
        let mut new = Sprite::new(image);
        new.frame = frame;
        world.insert(one, new);
    }
    if let Some(sprite) = world.get_mut::<Sprite>(one) {
        (sprite.tint, sprite.size) = (tint, Vec2::new(0., high));
    }
}

// --- On a canvas

/// The places of the parts in their picture, as in `sprites/cards/cards.toml`, for a canvas knows no names in a picture.
#[rustfmt::skip]
pub const PARTS_AT: [(&str, [f32; 4]); 29] = [
    ("gold", [1253., 0., 301., 420.]),
    ("green", [344., 0., 300., 421.]),
    ("silver", [1557., 0., 301., 420.]),
    ("violet", [647., 0., 300., 421.]),
    ("red", [0., 428., 301., 420.]),
    ("blue", [950., 0., 300., 421.]),
    ("plate", [194., 851., 238., 171.]),
    ("kind", [1166., 851., 177., 58.]),
    ("ring", [1476., 428., 242., 255.]),
    ("ribbon", [435., 851., 341., 125.]),
    ("flag", [995., 851., 168., 81.]),
    ("drop-red", [1861., 0., 105., 95.]),
    ("drop-green", [779., 851., 105., 95.]),
    ("drop-blue", [887., 851., 105., 95.]),
    ("gem-emerald", [1397., 851., 50., 47.]),
    ("gem-amber", [1551., 851., 44., 44.]),
    ("gem-ruby", [1598., 851., 44., 44.]),
    ("gem-sun", [1450., 851., 47., 47.]),
    ("gem-amethyst", [1500., 851., 48., 46.]),
    ("gem-diamond", [1974., 428., 48., 48.]),
    ("gem-star", [1346., 851., 48., 48.]),
    ("gem-nova", [1969., 0., 52., 58.]),
    ("back", [304., 428., 299., 383.]),
    ("back-gold", [606., 428., 287., 370.]),
    ("back-green", [896., 428., 287., 370.]),
    ("back-violet", [1186., 428., 287., 370.]),
    ("ground", [1721., 428., 250., 250.]),
    ("glow", [0., 0., 341., 425.]),
    ("shadow", [0., 851., 191., 233.]),
];
/// So many of its pixels are as wide as a card.
const PIXELS: f32 = 301.;

/// Paint a card on a canvas, such as `frame.canvas` in `draw`, or in `ui.canvas(..)`: its middle, how wide it is, and by how
/// many degrees it is turned to the left. All in units of that canvas, on which y goes down. A `picture` with a `frame` has
/// to be `sprites/icons.webp`. Without a `frame` it is any image, and `face:hero` and `figure:hero` are people of the world.
/// For others there is [`paint_with`]. A transform that you have set on the canvas ends with it.
pub fn paint(canvas: &mut Canvas, card: &Card, at: Vec2, wide: f32, degrees: f32) {
    paint_with(canvas, card, at, wide, degrees, |canvas, rect| match (card.picture.as_str(), card.frame.as_str()) {
        ("", _) => {}
        ("sprites/icons.webp", icon) => icons::draw(canvas, icon, rect, card.tint),
        (image, _) => canvas.draw_texture_rect(&Image::new(image, 1, 1), rect, false, card.tint, false),
    });
}
/// The same with a picture that you paint yourself, into this square.
pub fn paint_with(
    canvas: &mut Canvas,
    card: &Card,
    at: Vec2,
    wide: f32,
    degrees: f32,
    picture: impl FnOnce(&mut Canvas, Rect2),
) {
    let mut picture = Some(picture);
    draw_parts(canvas, below(card.glow).into_iter().chain(card.face()), at, wide, degrees, &mut |canvas, rect| {
        if let Some(picture) = picture.take() {
            picture(canvas, rect);
        }
    });
}
/// Its back.
pub fn paint_back(canvas: &mut Canvas, card: &Card, at: Vec2, wide: f32, degrees: f32) {
    let back = ("back", Vec2::ZERO, Part::Picture { frame: &card.back, tint: Color::WHITE });
    draw_parts(canvas, below(card.glow).into_iter().chain([back]), at, wide, degrees, &mut |_, _| {});
}

fn draw_parts<'a>(
    canvas: &mut Canvas,
    parts: impl Iterator<Item = (&'static str, Vec2, Part<'a>)>,
    at: Vec2,
    wide: f32,
    degrees: f32,
    own: &mut dyn FnMut(&mut Canvas, Rect2),
) {
    // Only a card that is turned needs a transform.
    let turned = degrees.abs() > 0.01;
    if turned {
        canvas.draw_set_transform(at, -f64::from(degrees).to_radians(), Vec2::ONE);
    }
    let zero = if turned { Vec2::ZERO } else { at };
    let place = |off: Vec2, size: Vec2| {
        let middle = zero + Vec2::new(off.x, -off.y) * f64::from(wide);
        Rect2::new(middle - size * 0.5, size)
    };
    let sheet = Image::new(SHEET, 1, 1);
    for (name, off, part) in parts {
        match part {
            Part::Picture { frame, tint } => {
                let Some((_, [x, y, w, h])) = PARTS_AT.iter().find(|(known, _)| *known == frame) else { continue };
                if tint.a <= 0.004 {
                    continue;
                }
                let rect = place(off, Vec2::new(*w, *h) * f64::from(wide / PIXELS * stretch(name)));
                let source = Rect2::new(Vec2::new(*x, *y), Vec2::new(*w, *h));
                canvas.draw_texture_rect_region(&sheet, rect, source, tint, false, true);
            }
            Part::Own { high, .. } => own(canvas, place(off, Vec2::splat(high * wide))),
            Part::Text { text, size, color, edge, .. } => {
                let all: Vec<&str> = text.lines().collect();
                let size = size * wide;
                let across = wide * 1.5;
                for (number, line) in all.iter().enumerate() {
                    let down = (number as f32 - (all.len() as f32 - 1.) * 0.5) * size * LINE + size * 0.36;
                    let left = place(off, Vec2::ZERO).position + Vec2::new(-across * 0.5, down);
                    let size = size.round().max(1.) as u16;
                    if edge > 0. {
                        let edge = (edge * wide).ceil().max(1.) as u16;
                        let dark = Color::hex(0x10141ccc);
                        canvas.draw_string_outline(fonts::TEXT, left, line, Align::Center, across, size, edge, dark);
                    }
                    canvas.draw_string(fonts::TEXT, left, line, Align::Center, across, size, color);
                }
            }
        }
    }
    if turned {
        canvas.draw_set_transform(Vec2::ZERO, 0., Vec2::ONE);
    }
}

/// A hand of cards on a canvas or in the interface, in its units, with y down.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Fan {
    /// The middle of the card in the middle.
    pub at: Vec2,
    /// How wide a card is.
    pub size: f32,
    /// All of them are not wider than this. With more cards these cover each other.
    pub wide: f32,
    /// `Fan`, or `Row` for a choice of cards. A `Stack` counts as a `Row`.
    pub form: Form,
    /// How much larger the chosen one is, and how far it comes up, in widths of a card.
    pub grows: f32,
    pub rises: f32,
}
impl Default for Fan {
    fn default() -> Self {
        Self { at: Vec2::ZERO, size: 150., wide: 760., form: Form::Fan, grows: 1.4, rises: 0.5 }
    }
}

/// Where a card of a [`Fan`] is, for [`paint`] and for a hotspot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Spot {
    /// Its middle, how wide it is, and by how many degrees it is turned.
    pub at: Vec2,
    pub wide: f32,
    pub degrees: f32,
}
impl Spot {
    /// The box around it, as if it was not turned.
    pub fn rect(&self) -> Rect2 {
        let size = HALF * f64::from(self.wide * 2.);
        Rect2::new(self.at - size * 0.5, size)
    }
    /// A part of the way to another place, in each tick: `spot.glide(&to, 0.2)`. A new card begins at the deck.
    pub fn glide(&mut self, to: &Self, part: f32) {
        self.at += (to.at - self.at) * f64::from(part);
        self.wide += (to.wide - self.wide) * part;
        self.degrees += (to.degrees - self.degrees) * part;
    }
}
impl Fan {
    /// The places of so many cards from left to right, which is also from back to front. The one that is `up` comes last.
    pub fn spots(&self, count: usize, up: Option<usize>) -> Vec<Spot> {
        let form = if self.form == Form::Fan { Form::Fan } else { Form::Row };
        let sizes = [self.size, self.wide, self.grows];
        let spot = |number| {
            let (off, degrees) = beside(form, sizes, count, number, up);
            let mut spot = Spot { at: self.at + Vec2::new(off.x, -off.y), wide: self.size, degrees };
            if up == Some(number) {
                spot.wide *= self.grows;
                spot.at.y = self.at.y - self.rises * self.size;
            }
            spot
        };
        (0..count).map(spot).collect()
    }
}

/// What somebody does with the cards of [`hand`], by their numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Picked {
    /// Under the pointer, or chosen with keys or a gamepad. Keep it in the state, and give it to `hand` as `up`.
    pub over: Option<usize>,
    pub clicked: Option<usize>,
}
/// A whole hand in the interface, over any world: it paints the cards, and each can be chosen with mouse, keys and gamepad.
/// With the `name` `hand` the widgets are `hand-0`, `hand-1`, for agents and tests.
pub fn hand(ui: &mut Ui, name: &str, cards: &[Card], fan: &Fan, up: Option<usize>) -> Picked {
    let spots = fan.spots(cards.len(), up);
    let window = ui.size();
    // What is anchored keeps the margin of the theme, and the places of a fan are those of the window.
    let margin = ui.theme().space.margin;
    ui.anchor(Anchor::TopLeft).offset(-margin, -margin).canvas(window.x, window.y, |canvas, _| {
        let order = (0..cards.len()).filter(|number| up != Some(*number)).chain(up);
        for (card, spot) in order.filter_map(|number| cards.get(number).zip(spots.get(number))) {
            paint(canvas, card, spot.at, spot.wide, spot.degrees);
        }
    });
    let mut picked = Picked::default();
    // It is chosen where it lies, and not where it has come up to, so that nothing flickers.
    let lies = fan.spots(cards.len(), None);
    for (number, card) in cards.iter().enumerate() {
        let rect = lies[number].rect();
        // Of one that lies below the next only a part is seen.
        let wide = lies.get(number + 1).map_or(rect.size.x, |next| next.rect().position.x - rect.position.x);
        let wide = wide.clamp(1., rect.size.x);
        let at = rect.position - Vec2::splat(margin);
        ui.anchor(Anchor::TopLeft).offset(at.x, at.y).width(wide).height(rect.size.y);
        let spot = ui.id(format!("{name}-{number}")).hotspot(&card.name);
        if spot.hovered() || spot.focused() {
            picked.over = Some(number);
        }
        if spot.clicked() {
            picked.clicked = Some(number);
        }
    }
    picked
}

/// One card as a widget, such as in a `ui.row(..)` or on a page with the deck.
pub fn one(ui: &mut Ui, card: &Card, wide: f32) {
    // With room for its stones and its ribbon.
    ui.canvas(wide * 1.2, wide * 1.58, |canvas, size| paint(canvas, card, size * 0.5, wide, 0.));
}
