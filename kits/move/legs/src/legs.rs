//! Walking, running, jumping, crouching, sliding and dodging in space, for whoever has a `character`.
//!
//! `move/third-person`, `move/first-person` and `move/top-down` have [`Legs`] and add a player and a camera. Somebody
//! else, such as an enemy, can have them too: keep a `Legs` in a component and call [`go`] in each step with what it
//! wants. The numbers are those that people think in, such as the height of a jump and the seconds to its top.
use super::health::{self, Blow, Health, Hit};
use super::moves;
use agentengine_game::physics::{Body, Shape};
use agentengine_game::prelude::*;
use agentengine_game::{Surface, Toward, Turns};
use std::collections::BTreeMap;

/// How somebody walks. It is a field of the components that use it: `third_person = { player = true, legs.run = 5 }`.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Legs {
    /// Metres per second, slowly. Figures of `animation/person` look best at 1.6, 4 and 6 metres per second.
    #[reflect(min = 0)]
    pub walk: f32,
    /// The usual speed.
    #[reflect(min = 0)]
    pub run: f32,
    #[reflect(min = 0)]
    pub sprint: f32,
    /// How fast it gets faster, in metres per second per second. 45 is at full speed after a tenth of a second.
    #[reflect(min = 0)]
    pub gain: f32,
    /// How fast it stops when it wants to go nowhere.
    #[reflect(min = 0)]
    pub brake: f32,
    /// How fast it turns around when it wants to go back.
    #[reflect(min = 0)]
    pub turn: f32,
    /// How well it steers in the air, in the same unit.
    #[reflect(min = 0)]
    pub air: f32,
    /// How much slower it is up a slope of 45 degrees. 0 is as fast as on level ground.
    #[reflect(min = 0, max = 1)]
    pub uphill: f32,
    /// What the ground does, by the `surface` of what it stands on.
    pub grounds: BTreeMap<String, Ground>,

    /// How high it jumps in metres, if the button is held. 0 cannot jump.
    #[reflect(min = 0)]
    pub height: f32,
    /// How high, if the button is only tapped.
    #[reflect(min = 0.05)]
    pub least: f32,
    /// Seconds from the ground to the top of the whole jump.
    #[reflect(min = 0.05)]
    pub rise: f32,
    /// Seconds from the top down to the same ground.
    #[reflect(min = 0.05)]
    pub fall: f32,
    /// It falls no faster than that, in metres per second.
    #[reflect(min = 0.1)]
    pub fastest: f32,
    /// So many seconds after an edge it can still jump.
    #[reflect(min = 0)]
    pub coyote: f32,
    /// A press is remembered for so many seconds, for whoever jumps or dodges a little too early.
    #[reflect(min = 0)]
    pub buffer: f32,
    /// So many jumps in the air, until it stands again. 1 is a double jump.
    pub air_jumps: u32,
    /// Whoever comes down faster than that, in metres per second, needs a moment before he runs again.
    #[reflect(min = 0)]
    pub heavy: f32,

    /// How high it is when it crouches, in metres. 0 cannot crouch.
    #[reflect(min = 0)]
    pub low: f32,
    /// How fast it goes then.
    #[reflect(min = 0)]
    pub crouch: f32,
    /// How much faster than its sprint it slides over the ground when it crouches in the middle of that, in metres per
    /// second. 0 does not slide.
    #[reflect(min = 0)]
    pub slide: f32,

    /// How far it dodges, in metres. 0 cannot dodge.
    #[reflect(min = 0)]
    pub dodge: f32,
    #[reflect(min = 0.05)]
    pub dodge_seconds: f32,
    /// For how long of that nothing hurts it, if it has a `health`.
    #[reflect(min = 0)]
    pub safe: f32,
    /// Seconds until the next one.
    #[reflect(min = 0)]
    pub rest: f32,

    /// What it does.
    #[reflect(live)]
    pub doing: Doing,
    #[reflect(memory)]
    pub notes: Notes,
}

impl Default for Legs {
    fn default() -> Self {
        let ground = |speed, grip| Ground { speed, grip };
        let grounds = [
            ("mud", ground(0.6, 0.7)),
            ("water", ground(0.7, 0.8)),
            ("snow", ground(0.85, 0.6)),
            ("sand", ground(0.9, 0.8)),
            ("ice", ground(1., 0.09)),
        ];
        Self {
            walk: 1.7,
            run: 4.2,
            sprint: 6.2,
            gain: 42.,
            brake: 50.,
            turn: 65.,
            air: 14.,
            uphill: 0.3,
            grounds: grounds.map(|(name, ground)| (name.to_owned(), ground)).into(),
            height: 1.25,
            least: 0.95,
            rise: 0.36,
            fall: 0.3,
            fastest: 20.,
            coyote: 0.1,
            buffer: 0.13,
            air_jumps: 0,
            heavy: 13.,
            low: 1.1,
            crouch: 1.4,
            slide: 1.2,
            dodge: 2.6,
            dodge_seconds: 0.34,
            safe: 0.26,
            rest: 0.3,
            doing: Doing::Stand,
            notes: Notes::default(),
        }
    }
}

/// What a kind of ground does to whoever walks on it.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Ground {
    /// How fast it goes there, as a part of its speed.
    #[reflect(min = 0)]
    pub speed: f32,
    /// How fast it starts, stops and turns there. Close to 0 it slides.
    #[reflect(min = 0)]
    pub grip: f32,
}
impl Default for Ground {
    fn default() -> Self {
        Self { speed: 1., grip: 1. }
    }
}

/// What somebody wants in one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Want {
    /// Where to, in the world. With a length of 1 it runs, and below 0.6 it walks.
    pub way: Vec3,
    pub jump: bool,
    pub sprint: bool,
    pub slow: bool,
    pub crouch: bool,
    pub dodge: bool,
    /// One press of `crouch` or `sprint` is enough: it crouches until the next one, and sprints until it stands.
    pub stays: bool,
    /// No faster than that, in metres per second, such as while it aims.
    pub most: Option<f32>,
}

/// What somebody with [`Legs`] does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Doing {
    #[default]
    Stand,
    Walk,
    Run,
    Sprint,
    Crouch,
    /// Up, because of a jump.
    Jump,
    Fall,
    /// Over the ground in the middle of a sprint, or down a slope that is too steep to stand on.
    Slide,
    Dodge,
    /// Thrown back by a blow, and hardly able to steer.
    Thrown,
    /// Its end. It does nothing any more.
    Down,
    /// It flies, swims or climbs: something else has set `gravity_scale` of its character to 0, and moves it.
    Other,
}

/// What [`Legs`] know from the ticks before. Times are in ticks that are left.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Notes {
    /// The buttons were down.
    pub jump: bool,
    pub crouch: bool,
    pub dodge: bool,
    pub sprint: bool,
    /// For how long a press counts, and a jump after an edge.
    pub jump_buffer: u32,
    pub dodge_buffer: u32,
    pub coyote: u32,
    pub air_jumps: u32,
    /// It rises because of a jump.
    pub jumping: bool,
    /// It crouches and sprints until something ends that.
    pub low: bool,
    pub sprints: bool,
    /// One press was enough the last time that somebody wanted something. Whoever wants nothing changes nothing in that.
    pub stays: bool,
    pub dodging: u32,
    pub rest: u32,
    pub slides: bool,
    /// Where it dodges or slides.
    pub way: Vec3,
    /// How fast it slides.
    pub glide: f32,
    /// Ticks for which it has been on too steep ground, for which it has not moved there, and where that is.
    pub steep: u32,
    pub wedged: u32,
    pub at: Vec3,
    pub thrown: u32,
    pub heavy: u32,
    pub stood: bool,
    pub ground: Option<Entity>,
    /// The velocity of the ground that it has left.
    pub carried: Vec3,
    /// How fast it can be along the ground without a blow, and how fast it fell.
    pub speed: f32,
    pub fell: f32,
    /// How much it goes up with each metre.
    pub slope: f32,
    /// How far it has gone since its last step, if it has no figure.
    pub gone: f32,
}

/// Something that has happened.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Event {
    pub who: Entity,
    pub what: What,
    /// At the feet.
    pub at: Vec3,
    /// How fast it was then. For `land` how fast it came down.
    pub speed: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum What {
    Jump,
    AirJump,
    Land,
    Dodge,
    /// It makes itself low, or stands up again.
    Crouch,
    Rise,
    /// It begins to slide.
    Slide,
    /// A blow throws it.
    Thrown,
    /// A foot comes down. Only of whoever has no figure: a figure makes the sounds of its feet itself.
    Step,
}

/// What has happened in a tick, for [`show`] and for the rules of the game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    pub events: Vec<Event>,
}

impl Told {
    /// Whether this has happened to anybody.
    pub fn has(&self, what: What) -> bool {
        self.events.iter().any(|event| event.what == what)
    }
}

/// A number that goes softly to where it should be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Spring {
    pub now: f32,
    pub speed: f32,
}
impl Spring {
    /// Without swinging, and almost there after twice as many seconds.
    pub fn go(&mut self, goal: f32, seconds: f32) -> f32 {
        let pull = 2. / seconds.max(0.02);
        let dt = Tick::DT as f32;
        let part = pull * dt;
        let fade = 1. / (1. + part + 0.48 * part * part + 0.235 * part * part * part);
        let away = self.now - goal;
        let push = (self.speed + pull * away) * dt;
        self.speed = (self.speed - pull * push) * fade;
        self.now = goal + (away + push) * fade;
        self.now
    }
}

/// The states of a graph that belong to walking. In every other one that plays once somebody is busy.
const OWN: [&str; 9] =
    ["jump", "land", "dodge", "dodge_back", "dodge_left", "dodge_right", "slide", "slide_up", "roll"];
/// The surfaces for which the engine has the sound of a step.
const STEPS: [&str; 7] = ["wood", "stone", "metal", "grass", "sand", "snow", "water"];
/// Of the physics, unless the game has changed it. Then everything is as much lighter or heavier.
const GRAVITY: f32 = 9.81;

fn ticks(seconds: f32) -> u32 {
    (seconds.max(0.) * 60.).round() as u32
}
fn level(way: Vec3) -> Vec3 {
    Vec3::new(way.x, 0., way.z)
}

impl Legs {
    /// Whether it stands, walks or crouches on the ground.
    pub fn stands(&self) -> bool {
        self.notes.stood
    }
    /// How far a dodge or a slide has come, from 0 to 1. 0 without one.
    pub fn dodged(&self) -> f32 {
        let all = ticks(self.dodge_seconds).max(1) as f32;
        if self.notes.dodging == 0 { 0. } else { 1. - self.notes.dodging as f32 / all }
    }

    /// How fast it wants to go on level ground.
    fn speed(&self, want: &Want, low: bool) -> f32 {
        let far = want.way.length().min(1.) as f32;
        let speed = if low {
            self.crouch * far
        } else if self.notes.sprints {
            self.sprint
        } else if want.slow {
            self.walk * far
        } else if far <= 0.6 {
            self.walk * far / 0.6
        } else {
            // On a stick the end of the way is a run. A key is always there.
            self.walk + (self.run - self.walk) * ((far - 0.6) / 0.35).min(1.)
        };
        want.most.map_or(speed, |most| speed.min(most))
    }

    /// The buttons: what has just gone down, and what is remembered of it.
    fn press(&mut self, want: &Want) -> bool {
        let notes = &mut self.notes;
        let count = |left: &mut u32, pressed: bool, seconds: f32| {
            *left = if pressed { ticks(seconds).max(1) } else { left.saturating_sub(1) };
        };
        count(&mut notes.jump_buffer, want.jump && !notes.jump, self.buffer);
        count(&mut notes.dodge_buffer, want.dodge && !notes.dodge, self.buffer);
        let pressed = want.crouch && !notes.crouch;
        let idle = want.way == Vec3::ZERO && !(want.jump || want.sprint || want.slow || want.crouch || want.dodge);
        notes.stays = want.stays || idle && notes.stays;
        if notes.stays {
            notes.low ^= pressed;
        } else if pressed || !want.crouch {
            notes.low = want.crouch;
        }
        let walks = want.way.length() > 0.3;
        let sprints = if notes.stays { notes.sprints || want.sprint && !notes.sprint } else { want.sprint };
        notes.sprints = sprints && walks && !notes.low && want.most.is_none();
        (notes.jump, notes.dodge, notes.crouch, notes.sprint) = (want.jump, want.dodge, want.crouch, want.sprint);
        pressed
    }
}

/// Turn what somebody wants into what its `character` does next, and tell what has happened. Call it once in each step
/// before `step.physics`, and not while the world is frozen.
pub fn go<C>(world: &mut World, step: &mut Step<C>, who: Entity, legs: &mut Legs, want: &Want, told: &mut Told) {
    let Some(mut body) = world.get::<Character>(who).cloned() else { return };
    let animator = moves::figure(world, who).and_then(|figure| world.get::<Animator>(figure));
    if animator.is_some_and(|animator| animator.paused > 0) {
        return;
    }
    if body.gravity_scale == 0. {
        // Whoever has done that moves it.
        (legs.doing, legs.notes) = (Doing::Other, Notes { jump: want.jump, dodge: want.dodge, ..Notes::default() });
        return;
    }
    let dt = Tick::DT as f32;
    let is_down = animator.is_some_and(|animator| animator.down) || world.get(who).is_some_and(Health::is_down);
    let mut want = if is_down { Want::default() } else { *want };
    want.way = level(want.way).limit_length(1.);
    let feet = feet(world, who);
    let mut tell = |what, speed: f32| told.events.push(Event { who, what, at: feet, speed });
    let pressed = legs.press(&want);
    let along = level(body.velocity);
    let fast = along.length() as f32;
    let (up, stood) = (body.velocity.y, body.on_ground);
    let was_low = body.tall.is_some();

    // What has happened since the last tick.
    let notes = &mut legs.notes;
    if stood {
        if !notes.stood {
            tell(What::Land, notes.fell);
            if notes.fell > legs.heavy {
                notes.heavy = ticks(0.28);
            }
        }
        (notes.coyote, notes.air_jumps, notes.jumping) = (ticks(legs.coyote) + 1, legs.air_jumps, false);
        notes.carried = Vec3::ZERO;
        let climbs = if fast > 0.5 { up / fast } else { 0. };
        notes.slope += (climbs - notes.slope) * 0.2;
    } else {
        notes.coyote = notes.coyote.saturating_sub(1);
        notes.jumping &= up > 0.;
        if notes.stood {
            let ground = notes.ground.and_then(|ground| world.get::<Body>(ground));
            notes.carried = ground.map_or(Vec3::ZERO, |ground| level(ground.velocity));
        }
    }
    notes.steep = if body.steep.is_some() { notes.steep + 1 } else { 0 };
    // Between two walls it neither stands nor slides. From there it can jump.
    notes.wedged = if notes.steep > 5 && feet.distance_to(notes.at) < 0.003 { notes.wedged + 1 } else { 0 };
    notes.at = feet;
    if notes.wedged > 10 {
        (notes.coyote, notes.carried) = (notes.coyote.max(1), Vec3::ZERO);
    }
    notes.heavy = notes.heavy.saturating_sub(1);
    notes.rest = notes.rest.saturating_sub(1);
    // A blow has made it faster than its legs do. Another ground, and coming down onto something steep, do that too.
    let calm = world.get::<Health>(who).is_none_or(|health| health.calm < 8);
    let same = notes.ground == body.ground && notes.stood == stood && notes.steep == 0;
    if same && calm && !is_down && fast > notes.speed + 1.2 {
        if notes.thrown == 0 {
            tell(What::Thrown, fast);
        }
        (notes.thrown, notes.dodging, notes.slides) = (ticks(0.25), 0, false);
    } else {
        notes.thrown = notes.thrown.saturating_sub(1);
    }
    let busy = {
        let shows = |name: &&str| moves::shows(world, who, name);
        moves::is_busy(world, who) && !OWN.iter().any(shows)
    };
    let notes = &mut legs.notes;
    let free = !busy && !is_down && notes.thrown == 0;

    // A dodge.
    if notes.dodge_buffer > 0 && legs.dodge > 0. && free && notes.rest == 0 && notes.dodging == 0 {
        let may = (stood || notes.coyote > 0) && !was_low;
        if may {
            let way = dodge_with(world, step, who, want.way);
            let notes = &mut legs.notes;
            (notes.dodge_buffer, notes.dodging, notes.way) = (0, ticks(legs.dodge_seconds).max(1), way);
            (notes.slides, notes.low, notes.jumping) = (false, false, false);
            if let Some(health) = world.get_mut::<Health>(who) {
                health.safe = health.safe.max(ticks(legs.safe));
            }
            tell(What::Dodge, legs.sprint);
        }
    }

    // A slide over the ground, out of a sprint.
    let notes = &mut legs.notes;
    if let Some(more) = Some(legs.slide).filter(|more| *more > 0. && legs.low > 0.)
        && pressed
        && stood
        && free
        && notes.dodging == 0
        && fast > (legs.run + legs.sprint) * 0.5
    {
        (notes.slides, notes.way, notes.glide) = (true, along.normalized(), fast + more);
        moves::play(world, step, who, &["slide"], 0.08);
        tell(What::Slide, fast);
    }
    let notes = &mut legs.notes;
    if notes.slides {
        // It gets slower, and faster down a slope.
        notes.glide = (notes.glide + (-7.5 - notes.slope * GRAVITY) * dt).min(fast.max(notes.glide - 1.) + 1.);
        notes.way = (notes.way + want.way * (2.2 * Tick::DT)).normalized();
        let ends = !stood || notes.glide < legs.crouch.max(1.5) || !notes.low || fast < 1. && notes.glide < legs.sprint;
        if ends {
            notes.slides = false;
            if moves::shows(world, who, "slide_on") {
                moves::play(world, step, who, &["slide_up"], 0.1);
            } else {
                moves::stop(world, who, "slide", 0.15);
            }
        }
    }

    // A jump. The forces come out of its height and its seconds.
    let notes = &mut legs.notes;
    let (rise, fall) = (legs.rise.max(0.05), legs.fall.max(0.05));
    let push = 2. * legs.height / rise;
    if notes.jump_buffer > 0 && legs.height > 0. && free && notes.dodging == 0 {
        if was_low {
            // Up first. If there is no room for that, nothing comes of it.
            (notes.low, notes.slides) = (false, false);
        } else if stood || notes.coyote > 0 || notes.air_jumps > 0 {
            if stood {
                body.jump = push;
                tell(What::Jump, fast);
            } else {
                body.velocity.y = push;
                if notes.coyote > 0 {
                    tell(What::Jump, fast);
                } else {
                    notes.air_jumps -= 1;
                    // In the air it goes at once where it wants to.
                    let way = if want.way == Vec3::ZERO { along } else { want.way * f64::from(fast.max(legs.run)) };
                    (body.velocity.x, body.velocity.z) = (way.x, way.z);
                    moves::play(world, step, who, &["jump"], 0.05);
                    tell(What::AirJump, fast);
                }
            }
            let notes = &mut legs.notes;
            (notes.jump_buffer, notes.coyote, notes.jumping) = (0, 0, true);
        }
    }

    // Low, or up again.
    let notes = &mut legs.notes;
    let low = legs.low > 0. && notes.low && (stood || was_low) && !is_down;
    if low != body.crouch.is_some() {
        body.crouch = low.then_some(legs.low);
        tell(if low { What::Crouch } else { What::Rise }, fast);
    }

    // How fast, and how fast to get there.
    let ground = if stood { surface(world, body.ground) } else { None };
    let ground = ground.and_then(|name| legs.grounds.get(name)).copied().unwrap_or_default();
    let mut speed = legs.speed(&want, low || was_low) * ground.speed;
    let notes = &mut legs.notes;
    if notes.heavy > 0 {
        speed *= 0.35;
    }
    if stood && notes.slope > 0. {
        speed *= 1. - legs.uphill * notes.slope.min(1.);
    }
    let mut goal = want.way.normalized() * f64::from(speed);
    let mut rate = if goal == Vec3::ZERO {
        legs.brake
    } else if along.dot(goal) < 0. {
        legs.turn
    } else {
        legs.gain
    } * ground.grip;
    if !stood {
        // Nobody brakes in the air, and what it stood on goes on.
        let own = along - notes.carried;
        let ahead = if goal == Vec3::ZERO { 0. } else { own.dot(goal.normalized()) };
        goal = goal.normalized() * ahead.max(speed.into()) + notes.carried;
        rate = if want.way == Vec3::ZERO { legs.air * 0.25 } else { legs.air };
    }
    if notes.thrown > 0 {
        rate = rate.min(10.);
    }
    let mut weight = {
        let up = 2. * legs.height.max(0.05) / (rise * rise);
        let rises = if stood { body.jump > 0. } else { body.velocity.y > 0. };
        match () {
            // A tap ends lower: from there on it is heavier.
            () if rises && notes.jumping && !want.jump => up * (legs.height / legs.least.max(0.05)).max(1.),
            () if rises => up,
            () => 2. * legs.height.max(0.05) / (fall * fall),
        }
    };
    if notes.slides {
        (goal, rate) = (notes.way * f64::from(notes.glide), 1000.);
    }
    if let Some(steep) = body.steep.filter(|_| notes.steep > 5 && !notes.jumping) {
        // Its weight pulls it down, and it can only steer a little to the side.
        let down = level(steep).normalized();
        goal = down * 6. + (want.way - down * want.way.dot(down)) * 3.;
        (rate, weight) = (9., weight.min(16.));
        let fast = body.velocity.length();
        if fast > 9. {
            body.velocity *= 9. / fast;
        }
    }
    if notes.dodging > 0 {
        let all = ticks(legs.dodge_seconds).max(1) as f32;
        let gone = 1. - notes.dodging as f32 / all;
        // Fast at once, and at the end as fast as a run.
        let first = legs.dodge / (all * dt) / 0.8167;
        (goal, rate) = (notes.way * f64::from(first * (1. - 0.55 * gone * gone)), 1000.);
        notes.dodging -= 1;
        if notes.dodging == 0 {
            notes.rest = ticks(legs.rest);
        }
    }
    let last = -(legs.fastest - weight * dt).max(0.);
    body.velocity.y = body.velocity.y.max(last);
    body.walk = goal;
    (body.acceleration, body.air_acceleration) = (rate, rate);
    body.gravity_scale = (weight / GRAVITY).max(0.01);
    // It stays on stairs that it runs down.
    body.snap = body.snap.max(body.step_height + 0.03);

    legs.doing = match () {
        () if is_down => Doing::Down,
        () if notes.thrown > 0 => Doing::Thrown,
        () if notes.dodging > 0 => Doing::Dodge,
        () if notes.slides || notes.steep > 5 => Doing::Slide,
        () if body.jump > 0. || notes.jumping => Doing::Jump,
        () if !stood => Doing::Fall,
        () if low || was_low => Doing::Crouch,
        () if speed < 0.05 => Doing::Stand,
        () if notes.sprints => Doing::Sprint,
        () if speed > (legs.walk + legs.run) * 0.5 => Doing::Run,
        () => Doing::Walk,
    };
    notes.speed = (goal.length() as f32).max(level(body.velocity).length() as f32);
    notes.fell = if stood { 0. } else { (-body.velocity.y).max(0.) };
    (notes.stood, notes.ground) = (stood, body.ground);
    if stood && !notes.slides && animator_of(world, who).is_none() {
        notes.gone += fast * dt;
        // Longer steps when it runs.
        if notes.gone > 0.55 + 0.12 * fast {
            notes.gone = 0.;
            tell(What::Step, fast);
        }
    }
    if let Some(own) = world.get_mut::<Character>(who) {
        *own = body;
    }
}

fn animator_of(world: &World, who: Entity) -> Option<&Animator> {
    world.get::<Animator>(moves::figure(world, who)?)
}

/// Where to, and the movement for it: seen from the front of whoever looks at something, else ahead.
fn dodge_with<C>(world: &mut World, step: &Step<C>, who: Entity, way: Vec3) -> Vec3 {
    let front = front(world, who);
    let (way, names) = if way == Vec3::ZERO {
        (-front, ["dodge_back", "dodge", "roll"])
    } else {
        let way = way.normalized();
        let looks = turner(world, who).and_then(|part| world.get::<Turns>(part));
        let (ahead, side) = (way.dot(front), way.dot(front.cross(Vec3::UP)));
        let name = match () {
            () if looks.is_none_or(|turns| turns.at == Toward::Walk) => "dodge",
            () if ahead.abs() >= side.abs() => {
                if ahead > 0. {
                    "dodge"
                } else {
                    "dodge_back"
                }
            }
            () => {
                if side > 0. {
                    "dodge_right"
                } else {
                    "dodge_left"
                }
            }
        };
        (way, [name, "dodge", "roll"])
    };
    moves::play(world, step, who, &names, 0.05);
    way
}

/// The part that [`Turns`]: itself, or its figure.
pub fn turner(world: &World, who: Entity) -> Option<Entity> {
    std::iter::once(who).chain(world.children(who).iter().copied()).find(|part| world.has::<Turns>(*part))
}

/// Where somebody looks, along the ground.
pub fn front(world: &World, who: Entity) -> Vec3 {
    let part = turner(world, who).or_else(|| moves::figure(world, who)).unwrap_or(who);
    level(world.global(part).basis * Vec3::FORWARD).normalized()
}

/// Let it look somewhere: where it walks, where the camera looks, at somebody or at a place.
pub fn look(world: &mut World, who: Entity, at: Toward) {
    let part = turner(world, who);
    if let Some(turns) = part.and_then(|part| world.get_mut::<Turns>(part)).filter(|turns| turns.at != at) {
        turns.at = at;
    }
}

/// The place on the ground where somebody stands.
pub fn feet(world: &World, who: Entity) -> Vec3 {
    let at = world.global(who).origin;
    let Some(collider) = world.get::<Collider>(who) else { return at };
    let half = match collider.shape {
        Shape::Capsule { height, .. } | Shape::Cylinder { height, .. } => height * 0.5,
        Shape::Box { size } => size.y * 0.5,
        Shape::Ball { radius } => radius,
        _ => return at,
    };
    at + Vec3::UP * f64::from(collider.offset.y - half)
}

/// The `surface` of a ground, or of the level that it is a part of.
pub fn surface(world: &World, ground: Option<Entity>) -> Option<&str> {
    let mut next = ground;
    while let Some(entity) = next {
        if let Some(Surface(name)) = world.get(entity) {
            return Some(name);
        }
        next = world.parent(entity);
    }
    None
}

/// Throw back whoever was hurt. `feel/hit` does that too, so call it only in a game without that.
pub fn knock(world: &mut World, hits: &[Hit]) {
    for hit in hits.iter().filter(|hit| hit.is_hurt() && !hit.slow) {
        if let Some(body) = hit.blow.to.and_then(|to| world.get_mut::<Character>(to)) {
            body.velocity += hit.blow.push;
        }
    }
}

/// Hurt everybody who came down faster than `from`, in metres per second, with so many points for each metre per
/// second above that. With the usual numbers 13 is a fall of 3 metres, and 17 of 5.
pub fn hurt_by_falls(world: &mut World, told: &Told, from: f32, points: f32) -> Vec<Hit> {
    let falls = told.events.iter().filter(|event| event.what == What::Land && event.speed > from);
    let blow = |event: &Event| Blow {
        to: Some(event.who),
        harm: (event.speed - from) * points,
        kind: "fall".into(),
        at: event.at,
        ..Blow::default()
    };
    let blows: Vec<Blow> = falls.map(blow).collect();
    blows.into_iter().map(|blow| health::hurt(world, blow)).filter(Hit::is_hurt).collect()
}

/// Dust under the feet, a short shake after a deep fall for the one whom the camera follows, and the steps of whoever
/// has no figure. Leave it out for a game with its own.
pub fn show<C>(world: &mut World, step: &mut Step<C>, told: &Told) {
    for event in &told.events {
        let own = world.all::<Rig>().any(|(_, rig)| rig.target == Some(event.who));
        match event.what {
            What::Land if event.speed > 7. => {
                step.effect(world, "dust", event.at);
                if own && event.speed > 12. {
                    step.shake(world, ((event.speed - 9.) * 0.035).clamp(0., 0.4), event.at);
                    step.rumble(0.5, 0.15);
                }
            }
            What::AirJump | What::Dodge | What::Slide => {
                step.effect(world, "dust", event.at);
                step.sound("whoosh", event.at).volume = 0.35;
            }
            What::Step => {
                let ground = world.get::<Character>(event.who).and_then(|own| own.ground);
                let known = surface(world, ground).filter(|name| STEPS.contains(name));
                let name = known.map_or("step".to_owned(), |name| format!("step-{name}"));
                step.sound(&name, event.at).volume = (0.15 + event.speed * 0.07).min(0.6);
            }
            _ => {}
        }
    }
}

/// Adds the keys, except for those that the game has already.
pub fn keys(bindings: &mut Bindings) {
    let mut axis = |name: &str, label: &str, keys: [&str; 3]| {
        if !bindings.axes().contains_key(name) {
            bindings.axis(name, keys).label(name, label);
        }
    };
    axis("right", "Left/Right", ["a/d", "left/right", "pad left x"]);
    axis("ahead", "Back/Ahead", ["s/w", "down/up", "pad left y"]);
    let mut action = |name: &str, label: &str, keys: &[&str]| {
        if !bindings.actions().contains_key(name) {
            match *keys {
                [one] => bindings.action(name, [one]),
                [one, other] => bindings.action(name, [one, other]),
                [one, other, third] => bindings.action(name, [one, other, third]),
                _ => return,
            }
            .label(name, label);
        }
    };
    action("jump", "Jump", &["space", "pad south"]);
    action("sprint", "Sprint", &["shift", "pad left stick"]);
    action("slow", "Walk slowly", &["x"]);
    action("crouch", "Crouch", &["c", "ctrl", "pad right stick"]);
    action("dodge", "Dodge", &["alt", "pad east"]);
}

/// What the keys want, as the camera looks.
pub fn read(world: &World, input: &Controls) -> Want {
    Want {
        way: View::of(world).along(input.vector("right", "ahead")),
        jump: input.held("jump"),
        sprint: input.held("sprint"),
        slow: input.held("slow"),
        crouch: input.held("crouch"),
        dodge: input.held("dodge"),
        // Nobody holds down a stick for long.
        stays: input.device() == agentengine_game::Device::Pad,
        most: None,
    }
}
