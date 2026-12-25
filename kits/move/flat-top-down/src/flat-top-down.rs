//! Somebody who walks in a flat world seen from above: with a stick or keys, a dash, facing, and blows that throw back.
use super::health::{Health, Hit};
use agentengine_game::physics::Character2;
use agentengine_game::prelude::*;
use agentengine_game::sprite::{Sprite, SpriteAnimation};

/// Walks on its [`Character2`]. Lengths are units of the world and times are seconds, so that everybody can imagine
/// them. Its `wish` moves it: the player's keys, an enemy, a test and a tool all write it, and [`step`] uses it up.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct FlatTopDown {
    /// The keys move this one.
    pub player: bool,
    /// What it wants in this tick.
    #[reflect(live)]
    pub wish: Wish,
    /// Units per second.
    #[reflect(min = 0)]
    pub speed: f32,
    /// How long it takes from standing to its full speed, and back.
    #[reflect(min = 0, max = 5)]
    pub start: f32,
    #[reflect(min = 0, max = 5)]
    pub stop: f32,
    /// Multiplied with its speed: 0.5 in mud or while it aims, and 0 holds it.
    #[reflect(min = 0)]
    pub pace: f32,
    pub ways: Ways,
    /// It has a dash.
    pub dash: bool,
    #[reflect(min = 0)]
    pub dash_length: f32,
    #[reflect(min = 0.02, max = 2)]
    pub dash_seconds: f32,
    /// Until the next one.
    #[reflect(min = 0)]
    pub dash_rest: f32,
    /// Nothing hurts it during a dash, if it has a `health`.
    pub dash_safe: bool,
    /// How long it cannot walk after a blow that has thrown it back.
    #[reflect(min = 0, max = 5)]
    pub daze: f32,

    /// What it does now, for rules, sounds and pictures.
    #[reflect(live)]
    pub doing: Doing,
    /// Where it looks, with a length of 1.
    pub looks: Vec2,
    /// The same as one of four. At a slant it keeps the last one, so that it does not flicker.
    #[reflect(live)]
    pub side: Side,
    /// What it remembers from tick to tick.
    #[reflect(memory)]
    pub notes: Notes,
}

impl Default for FlatTopDown {
    fn default() -> Self {
        Self {
            player: false,
            wish: Wish::default(),
            speed: 4.6,
            start: 0.09,
            stop: 0.07,
            pace: 1.,
            ways: Ways::Free,
            dash: false,
            dash_length: 2.6,
            dash_seconds: 0.16,
            dash_rest: 0.3,
            dash_safe: true,
            daze: 0.25,
            doing: Doing::Stand,
            looks: Vec2::new(0., -1.),
            side: Side::Down,
            notes: Notes::default(),
        }
    }
}

/// What somebody wants in one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Wish {
    /// To where, as a stick says it. A length of 1 is its full speed.
    pub walk: Vec2,
    /// Where it looks, as a direction. Without one it looks where it walks.
    pub look: Vec2,
    pub dash: bool,
}

/// In which directions it can walk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Ways {
    /// Any, as a stick says.
    #[default]
    Free,
    Eight,
    /// Of two keys the one that was pressed last counts.
    Four,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Side {
    #[default]
    Down,
    Up,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Doing {
    #[default]
    Stand,
    Walk,
    /// Against something that does not give way, or not so fast.
    Push,
    Dash,
    /// Thrown back by a blow.
    Hurt,
    /// Its `health` is at an end.
    Down,
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Notes {
    /// It was held in the last tick already.
    pub dash: bool,
    /// Ticks for which a press of the dash still counts.
    pub dash_buffer: u32,
    pub dashing: u32,
    pub dash_way: Vec2,
    pub dash_rest: u32,
    pub dazed: u32,
    /// How fast the last blow has thrown it.
    pub thrown: f32,
    /// For `Four`: it goes up or down.
    pub upright: bool,
    pub held: [bool; 2],
    /// Ticks for which something is in its way.
    pub pushes: u32,
}

/// Something that has happened in a step.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Event {
    pub who: Entity,
    pub what: What,
    pub at: Vec2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum What {
    Dash,
    /// It has begun to push against something.
    Push,
    /// A foot of a picture without clips, see [`Walks`].
    Step,
}

/// For the picture of somebody, whose origin or pivot is at the feet: on the entity that walks, or better on a part of
/// it. It shows where that looks, plays clips, and without clips it hops from foot to foot. It sees by itself how its
/// entity moves, so that it also fits somebody whom an `agent2`, `move/grid` or code of the game moves.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Walks {
    pub faces: Faces,
    /// The direction in which it is drawn, in degrees: 0 is right, 90 up, 180 left.
    pub drawn: f32,
    /// The clips in the sheet of its picture, out of `idle walk run dash push hurt die`. What is missing is shown by
    /// another one. With `faces = "four"` they are called `walk-down`, `walk-up` and `walk-side`, which is to the
    /// right.
    pub clips: Vec<String>,
    /// For how many units per second the clips `walk` and `run` are made, so that no foot slides.
    #[reflect(min = 0.01)]
    pub walk: f32,
    #[reflect(min = 0.01)]
    pub run: f32,
    /// Without a `sprite_animation` it hops so high with each step, in units,
    #[reflect(min = 0)]
    pub hop: f32,
    /// leans over so far, in degrees,
    pub lean: f32,
    /// and its steps are so long.
    #[reflect(min = 0.05)]
    pub stride: f32,

    /// Units per second.
    #[reflect(live)]
    pub speed: f32,
    /// How many steps it has gone. At a whole number both feet are on the ground.
    #[reflect(memory)]
    pub steps: f32,
    #[reflect(memory)]
    pub last: Option<Vec2>,
    #[reflect(memory)]
    pub way: Vec2,
}

impl Default for Walks {
    fn default() -> Self {
        Self {
            faces: Faces::Two,
            drawn: 0.,
            clips: ["idle", "walk", "run", "dash", "push", "hurt", "die"].map(String::from).to_vec(),
            walk: 1.3,
            run: 4.7,
            hop: 0.1,
            lean: 6.,
            stride: 0.75,
            speed: 0.,
            steps: 0.,
            last: None,
            way: Vec2::new(1., 0.),
        }
    }
}

/// How a picture shows where somebody looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Faces {
    /// To the right or the left, mirrored.
    #[default]
    Two,
    /// Down, up, and to the side, by its clips.
    Four,
    /// Everywhere: it turns, for what is drawn exactly from above.
    All,
    /// It stays as it is.
    No,
}

/// Keys and gamepad: the axes `right` and `up`, those of the right stick, and `dash`. What the game has bound already
/// stays.
pub fn keys(keys: &mut Bindings) {
    if !keys.axes().contains_key("right") {
        keys.axis("right", ["a/d", "left/right", "pad left x", "pad left/pad right"]).label("right", "Left/Right");
    }
    if !keys.axes().contains_key("up") {
        keys.axis("up", ["s/w", "down/up", "pad left y", "pad down/pad up"]).label("up", "Down/Up");
    }
    if !keys.axes().contains_key("look right") {
        keys.axis("look right", ["pad right x"]).label("look right", "Look left/right");
    }
    if !keys.axes().contains_key("look up") {
        keys.axis("look up", ["pad right y"]).label("look up", "Look down/up");
    }
    if !keys.actions().contains_key("dash") {
        keys.action("dash", ["space", "shift", "pad south", "pad right shoulder"]).label("dash", "Dash");
    }
}

impl Wish {
    /// What the player wants. `None` if that is nothing, or if nobody in the world has `player = true`.
    pub fn read(world: &World, input: &Controls) -> Option<Self> {
        world.all::<FlatTopDown>().find(|(_, one)| one.player)?;
        let walk = Vec2::new(input.axis("right"), input.axis("up"));
        let look = Vec2::new(input.axis("look right"), input.axis("look up"));
        let wish = Self { walk, look, dash: input.held("dash") };
        (wish != Self::default()).then_some(wish)
    }
    /// Let everybody with `player = true` want this in this tick.
    pub fn give(self, world: &mut World) {
        world.each::<&mut FlatTopDown>(|_, one| {
            if one.player {
                one.wish = self;
            }
        });
    }
}

pub fn types(types: &mut Types) {
    types.add::<FlatTopDown>().add::<Walks>();
}

const DT: f32 = Tick::DT as f32;

fn ticks(seconds: f32) -> u32 {
    (seconds.max(0.) / DT).round() as u32
}

/// One tick for all of them and their pictures. Before `step.physics2(..)`.
pub fn step<C>(world: &mut World, step: &mut Step<C>) -> Vec<Event> {
    let mut told = Vec::new();
    if step.is_frozen(world) {
        return told;
    }
    for who in world.having::<(&FlatTopDown, &Character2, &Transform2)>() {
        let Some(mut me) = world.get::<FlatTopDown>(who).cloned() else { continue };
        let Some(mut body) = world.get::<Character2>(who).cloned() else { continue };
        let at = world.get::<Transform2>(who).map_or(Vec2::ZERO, |place| place.position);
        let is_down = world.get::<Health>(who).is_some_and(Health::is_down);
        let was = me.doing;
        me.go(&mut body, is_down);
        let what = match me.doing {
            Doing::Dash if was != Doing::Dash => Some(What::Dash),
            Doing::Push if was != Doing::Push => Some(What::Push),
            _ => None,
        };
        told.extend(what.map(|what| Event { who, what, at }));
        if me.doing == Doing::Dash
            && me.dash_safe
            && let Some(health) = world.get_mut::<Health>(who)
        {
            health.safe = health.safe.max(2);
        }
        world.insert(who, me);
        world.insert(who, body);
    }
    walks(world, &mut told);
    told
}

/// Throw somebody who was hurt by others back, by the `push` of the blows. `feel/hit` does it too.
pub fn knock(world: &mut World, hits: &[Hit]) {
    for hit in hits.iter().filter(|hit| hit.is_hurt() && hit.blow.push != Vec3::ZERO) {
        let Some(who) = hit.blow.to else { continue };
        let push = Vec2::new(hit.blow.push.x, hit.blow.push.y);
        if let Some(me) = world.get_mut::<FlatTopDown>(who) {
            me.notes = Notes { dazed: ticks(me.daze), thrown: push.length() as f32, ..Notes::default() };
        } else {
            continue;
        }
        if let Some(body) = world.get_mut::<Character2>(who) {
            body.velocity = push;
        }
    }
}

impl FlatTopDown {
    fn go(&mut self, body: &mut Character2, is_down: bool) {
        // Nothing pulls it down the picture, and it pushes to every side.
        body.top_down = true;
        let wish = std::mem::take(&mut self.wish);
        let notes = &mut self.notes;
        notes.dash_rest = notes.dash_rest.saturating_sub(1);
        notes.dash_buffer = if wish.dash && !notes.dash { 8 } else { notes.dash_buffer.saturating_sub(1) };
        notes.dash = wish.dash;
        if is_down || notes.dazed > 0 {
            notes.dazed = notes.dazed.saturating_sub(1);
            notes.dashing = 0;
            self.doing = if is_down { Doing::Down } else { Doing::Hurt };
            // It slides out as long as it is dazed.
            let brakes = self.notes.thrown.max(self.speed) / self.daze.max(DT);
            (body.walk, body.acceleration, body.air_acceleration) = (Vec2::ZERO, brakes, brakes);
            return;
        }
        let walk = self.way(wish.walk);
        if self.dashes(body, walk) {
            return;
        }
        body.walk = walk * f64::from(self.speed * self.pace);
        // Towards another speed always in the same time, however fast it is.
        let slows = body.walk.length() < body.velocity.length() - 0.01;
        let change = self.speed.max(0.1) / (if slows { self.stop } else { self.start }).max(DT);
        // A turn is a stop and a start at once.
        let turns = body.walk.dot(body.velocity) < 0.;
        let change = if turns { change * 2. } else { change };
        (body.acceleration, body.air_acceleration) = (change, change);
        let look = if wish.look.length() > 0.2 { wish.look } else { walk };
        self.look(look);
        let wall = body.wall.filter(|wall| walk != Vec2::ZERO && wall.dot(walk.normalized()) < -0.8);
        self.notes.pushes = if wall.is_some() { self.notes.pushes + 1 } else { 0 };
        self.doing = match walk.length() > 0.05 {
            true if self.notes.pushes > 5 => Doing::Push,
            true => Doing::Walk,
            false => Doing::Stand,
        };
    }

    /// The direction of a stick, as far as it may.
    fn way(&mut self, walk: Vec2) -> Vec2 {
        let walk = if walk.is_finite() { walk } else { Vec2::ZERO };
        let strength = walk.length().min(1.);
        let held = [walk.x.abs() > 0.3, walk.y.abs() > 0.3];
        let new = [held[0] && !self.notes.held[0], held[1] && !self.notes.held[1]];
        self.notes.held = held;
        if strength < 0.05 {
            return Vec2::ZERO;
        }
        match self.ways {
            Ways::Free => walk.normalized() * strength,
            Ways::Eight => {
                let part = |part: f32| if f64::from(part.abs()) > strength * 0.38 { part.signum() } else { 0. };
                Vec2::new(part(walk.x), part(walk.y)).normalized() * strength
            }
            Ways::Four => {
                self.notes.upright = match (held, new) {
                    ([true, true], [_, true]) => true,
                    ([true, true], [true, _]) => false,
                    ([true, true], _) => self.notes.upright,
                    _ => walk.y.abs() > walk.x.abs(),
                };
                let one =
                    if self.notes.upright { Vec2::new(0., walk.y.signum()) } else { Vec2::new(walk.x.signum(), 0.) };
                one * strength
            }
        }
    }

    fn look(&mut self, to: Vec2) {
        if to.length() < 0.05 {
            return;
        }
        self.looks = to.normalized();
        let (x, y) = (self.looks.x, self.looks.y);
        let stays = match self.side {
            Side::Left => x < 0.,
            Side::Right => x > 0.,
            Side::Down => y < 0.,
            Side::Up => y > 0.,
        };
        // The other pair of sides has to be clearly nearer.
        let sideways = matches!(self.side, Side::Left | Side::Right);
        let share = if !stays { 1. } else { 1.2 };
        let sideways = if sideways { y.abs() <= x.abs() * share } else { x.abs() > y.abs() * share };
        self.side = match sideways {
            true if x < 0. => Side::Left,
            true => Side::Right,
            false if y > 0. => Side::Up,
            false => Side::Down,
        };
    }

    /// Whether it dashes in this tick.
    fn dashes(&mut self, body: &mut Character2, walk: Vec2) -> bool {
        let notes = &mut self.notes;
        if notes.dashing == 0 {
            if !self.dash || notes.dash_buffer == 0 || notes.dash_rest > 0 {
                return false;
            }
            notes.dashing = ticks(self.dash_seconds).max(1) + 1;
            notes.dash_way = if walk == Vec2::ZERO { self.looks } else { walk.normalized() };
            notes.dash_buffer = 0;
            let way = notes.dash_way;
            self.look(way);
        }
        let notes = &mut self.notes;
        notes.dashing -= 1;
        let speed = self.dash_length / (ticks(self.dash_seconds).max(1) as f32 * DT);
        if notes.dashing == 0 {
            notes.dash_rest = ticks(self.dash_rest);
            // Out of it with the speed of a walk, so that it neither stops nor slides.
            body.velocity = notes.dash_way * f64::from(speed.min(self.speed));
            return false;
        }
        body.walk = notes.dash_way * f64::from(speed);
        body.velocity = body.walk;
        (body.acceleration, body.air_acceleration) = (1e4, 1e4);
        self.doing = Doing::Dash;
        true
    }
}

/// All pictures.
fn walks(world: &mut World, told: &mut Vec<Event>) {
    for part in world.having::<(&Walks, &Transform2)>() {
        let own = world.has::<Character2>(part) || world.parent(part).is_none();
        let Some(who) = (if own { Some(part) } else { world.parent(part) }) else { continue };
        let Some(at) = world.get::<Transform2>(who).map(|place| place.position) else { continue };
        let Some(mut look) = world.get::<Walks>(part).cloned() else { continue };
        let me = world.get::<FlatTopDown>(who);
        let moved = at - look.last.replace(at).unwrap_or(at);
        let far = moved.length() as f32;
        // Not after a jump to another place.
        look.speed = if far > 1. { 0. } else { far / DT };
        let doing = me.map_or(if look.speed > 0.05 { Doing::Walk } else { Doing::Stand }, |me| me.doing);
        let side = me.map(|me| me.side);
        match me {
            Some(me) => look.way = me.looks,
            None if look.speed > 0.05 => look.way = moved.normalized(),
            None => {}
        }
        let clips = world.get_mut::<SpriteAnimation>(part);
        let has_clips = clips.is_some();
        if let Some(animation) = clips {
            look.play(animation, doing, side);
        }
        let (up, degrees) = if has_clips { (0., 0.) } else { look.hops(doing, who, at, told) };
        look.place(world, part, own, up, degrees);
        world.insert(part, look);
    }
}

impl Walks {
    /// The best clip that there is.
    fn play(&self, animation: &mut SpriteAnimation, doing: Doing, side: Option<Side>) {
        let choices: &[&str] = match doing {
            Doing::Stand => &["idle"],
            Doing::Walk if self.speed > (self.walk + self.run) * 0.45 => &["run", "walk", "idle"],
            Doing::Walk => &["walk", "run", "idle"],
            Doing::Push => &["push", "walk", "idle"],
            Doing::Dash => &["dash", "run", "walk", "idle"],
            Doing::Hurt => &["hurt", "idle"],
            Doing::Down => &["die", "hurt", "idle"],
        };
        let Some(name) = choices.iter().find(|name| self.clips.iter().any(|clip| clip == *name)) else { return };
        animation.speed = match (*name, doing) {
            ("walk", Doing::Walk | Doing::Dash) => (self.speed / self.walk).clamp(0.5, 3.),
            ("run", _) => (self.speed / self.run).clamp(0.5, 2.),
            _ => 1.,
        };
        if self.faces != Faces::Four {
            return animation.play(name);
        }
        let upright = if self.way.y > 0. { Side::Up } else { Side::Down };
        let side = side.unwrap_or(if self.way.x.abs() > self.way.y.abs() { Side::Right } else { upright });
        let side = match side {
            Side::Down => "down",
            Side::Up => "up",
            Side::Left | Side::Right => "side",
        };
        animation.play(&format!("{name}-{side}"));
    }

    /// From one foot to the other: how high it is, and how far it leans over.
    fn hops(&mut self, doing: Doing, who: Entity, at: Vec2, told: &mut Vec<Event>) -> (f32, f32) {
        let before = self.steps;
        if matches!(doing, Doing::Walk | Doing::Push) && self.speed > 0.05 {
            // Whoever is held up by a wall steps on the spot.
            self.steps += (self.speed * DT / self.stride).max(0.02);
        } else {
            // To the end of the step that it is in.
            self.steps = (self.steps + 0.12).min(self.steps.ceil());
        }
        if self.steps.floor() > before.floor() && self.steps > before {
            told.push(Event { who, what: What::Step, at });
        }
        let share = self.steps.fract();
        let foot = if self.steps as i64 % 2 == 0 { 1. } else { -1. };
        let arc = 4. * share * (1. - share);
        (self.hop * arc, self.lean * arc * foot)
    }

    fn place(&self, world: &mut World, part: Entity, own: bool, up: f32, degrees: f32) {
        let left = (self.drawn - 180.).abs() < 90.;
        let mirrored = matches!(self.faces, Faces::Two | Faces::Four) && self.way.x.abs() > 0.05;
        let has_sprite = world.has::<Sprite>(part);
        if let Some(sprite) = world.get_mut::<Sprite>(part).filter(|_| mirrored) {
            sprite.flip_x = (self.way.x < 0.) != left;
        }
        let turn = self.faces == Faces::All;
        let Some(place) = world.get_mut::<Transform2>(part) else { return };
        if turn {
            let to = self.way.angle().to_degrees() as f32 - self.drawn;
            let off = (to - place.degrees + 180.).rem_euclid(360.) - 180.;
            // Quickly, but not at once.
            place.degrees += off * 0.35;
        } else if !own {
            place.degrees = degrees;
        }
        if own {
            return;
        }
        place.position.y = up;
        if mirrored && !has_sprite {
            place.scale.x = place.scale.x.abs() * if (self.way.x < 0.) != left { -1. } else { 1. };
        }
    }
}

/// Dust and sounds, as most games want them, from what [`step`] has told.
pub fn show<C>(world: &mut World, step: &mut Step<C>, told: &[Event]) {
    for event in told {
        match event.what {
            What::Dash => {
                step.effect(world, "flat-top-down-dash", event.at);
                let sound = step.sound("whoosh", event.at);
                (sound.pitch, sound.volume) = (1.3, 0.6);
            }
            What::Step => {
                step.effect(world, "flat-top-down-step", event.at);
                step.sound("step", event.at).volume = 0.3;
            }
            What::Push => {}
        }
    }
}
