//! Running, jumping and all that belongs to it, in a flat world seen from the side.
//!
//! What somebody wants is `platformer.wish`, whoever writes it: the player, a script or an enemy. [`step`] turns it
//! into what the `character2` of the engine does next, and tells what has happened. The numbers are those that people
//! think in, such as the height of a jump and the seconds to its top, and the forces come out of them.
use super::health::{self, Blow, Health, Hit};
use agentengine_game::math::Transform2D;
use agentengine_game::physics::{BodyKind, Shape2 as Solid};
use agentengine_game::prelude::*;
use agentengine_game::sprite::global2;

/// Somebody who runs and jumps. Its entity has a `character2` and a `collider2` too, and its picture is a part with
/// [`Looks`]. Seconds count from a tick to the next one, so shorter times than 0.017 are none.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Platformer {
    /// The one that the player moves.
    pub player: bool,
    /// What it wants in this tick. The step takes it, so write it in each tick for as long as it goes on.
    #[reflect(wish)]
    pub wish: Wish,

    /// The fastest run, in units per second.
    #[reflect(min = 0)]
    pub speed: f32,
    /// Seconds from standing to the fastest run.
    #[reflect(min = 0)]
    pub start: f32,
    /// Seconds from there to standing, when nothing is pressed.
    #[reflect(min = 0)]
    pub stop: f32,
    /// The same when it wants to run back.
    #[reflect(min = 0)]
    pub turn: f32,
    /// How well it steers in the air: 1 is as on the ground, 0 not at all.
    #[reflect(min = 0, max = 2)]
    pub air: f32,

    /// How high it jumps in units, if the button is held.
    #[reflect(min = 0.05)]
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
    /// How much of its weight it has around the top: 1 is all of it, and with less it hangs there for a moment. Neither
    /// the height nor the seconds change by it.
    #[reflect(min = 0.1, max = 1)]
    pub light: f32,
    /// It falls no faster than that, in units per second.
    #[reflect(min = 0.1)]
    pub fastest: f32,
    /// So many seconds after an edge it can still jump.
    #[reflect(min = 0)]
    pub coyote: f32,
    /// A press is remembered for so many seconds, for whoever jumps or dashes a little too early.
    #[reflect(min = 0)]
    pub buffer: f32,
    /// So far it slips past an edge that its head or its feet have only just hit, in units.
    #[reflect(min = 0)]
    pub corner: f32,

    /// So many jumps in the air, until it stands again. 1 is a double jump.
    pub air_jumps: u32,
    /// How high they are.
    #[reflect(min = 0.05)]
    pub air_height: f32,

    /// It slides down walls and jumps off from them.
    pub walls: bool,
    /// How fast it slides, in units per second.
    #[reflect(min = 0)]
    pub slide: f32,
    /// How fast it goes away from the wall. Up it goes as high as in every jump.
    #[reflect(min = 0)]
    pub kick: f32,

    /// It dashes, in eight directions, and once in the air.
    pub dash: bool,
    /// How far, in units.
    #[reflect(min = 0)]
    pub dash_length: f32,
    /// How many seconds that takes.
    #[reflect(min = 0.02)]
    pub dash_seconds: f32,
    /// Seconds until the next one, from the end of the last.
    #[reflect(min = 0)]
    pub dash_rest: f32,

    /// How fast it climbs, in units per second.
    #[reflect(min = 0)]
    pub climb: f32,
    /// How fast it swims.
    #[reflect(min = 0)]
    pub swim: f32,

    /// Below this height it has fallen out of the level.
    pub lost: f32,
    /// Seconds from the end of the player until it is back at the last `respawn`, or where it began. 0 leaves it to the
    /// game: see [`bring_back`]. Without `player` it stays down.
    #[reflect(min = 0)]
    pub back_after: f32,
    /// What it loses in a pit, on spikes and in water. Half a second later it stands on the last safe ground again, and
    /// not at the last `respawn`. `null`: spikes throw it away, and whoever has fallen out of the level is at its end.
    ///
    /// Spikes and water are the [`Spikes`] and all tiles with the tag `spikes`, `water` or `lava`. In a [`Pool`] it swims.
    /// Safe is ground on both sides of its feet, that does not move, with no spikes and no enemy near.
    #[reflect(min = 0, added)]
    pub setback: Option<f32>,

    /// The first word of its dust and drops in `assets/effects`: `platformer` is round and soft, and `pixel` of
    /// `flat/pixel-platformer` has square grains. Without a word there are none.
    #[reflect(added)]
    pub dust: String,

    /// What it does, for its picture.
    #[reflect(live)]
    pub doing: Doing,
    /// 1 to the right, -1 to the left.
    #[reflect(live)]
    pub looks: f32,
    /// Where it comes back.
    #[reflect(live)]
    pub back: Option<Vec2>,
    #[reflect(memory)]
    pub notes: Notes,
}

impl Default for Platformer {
    fn default() -> Self {
        Self {
            player: false,
            wish: Wish::default(),
            speed: 7.5,
            start: 0.14,
            stop: 0.1,
            turn: 0.09,
            air: 0.75,
            height: 3.3,
            least: 1.1,
            rise: 0.4,
            fall: 0.33,
            light: 0.5,
            fastest: 19.,
            coyote: 0.1,
            buffer: 0.13,
            corner: 0.25,
            air_jumps: 0,
            air_height: 2.4,
            walls: false,
            slide: 2.6,
            kick: 8.,
            dash: false,
            dash_length: 3.6,
            dash_seconds: 0.17,
            dash_rest: 0.2,
            climb: 4.2,
            swim: 4.6,
            lost: -20.,
            back_after: 0.8,
            setback: None,
            dust: "platformer".into(),
            doing: Doing::Stand,
            looks: 1.,
            back: None,
            notes: Notes::default(),
        }
    }
}

/// What somebody wants in one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Wish {
    /// To the right and up, each up to 1. Up and down climbs, swims and aims a dash. Down with `jump` falls through a
    /// platform.
    pub walk: Vec2,
    /// The button is down. The longer it is held, the higher the jump.
    pub jump: bool,
    /// The same for the dash.
    pub dash: bool,
}

/// What a [`Platformer`] does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Doing {
    #[default]
    Stand,
    Run,
    /// It still slides to one side and wants to the other.
    Turn,
    /// Against something that does not let it through, or that gives way slowly.
    Push,
    Jump,
    Fall,
    /// Down a wall.
    Slide,
    Climb,
    Swim,
    Dash,
    /// Thrown about, and nobody steers it.
    Hurt,
    /// Its end.
    Down,
}

/// What a [`Platformer`] knows from the ticks before. Times are in ticks that are left.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Notes {
    /// The buttons were down.
    pub jump: bool,
    pub dash: bool,
    /// For how long the presses count, a jump after an edge, and one off a wall that is on this side.
    #[reflect(wish)]
    pub jump_buffer: u32,
    #[reflect(wish)]
    pub dash_buffer: u32,
    pub coyote: u32,
    pub wall: u32,
    pub wall_side: f32,
    /// How long it is pushed off a wall or thrown about, without its own will.
    pub kicked: u32,
    pub dazed: u32,
    /// Of the dash: how long it goes on and to where, and when the next one can come.
    pub dashing: u32,
    pub dash_way: Vec2,
    pub dash_rest: u32,
    pub can_dash: bool,
    pub air_jumps: u32,
    /// It rises because of a jump, which ends lower when the button is let go, and that has happened.
    pub jumping: bool,
    pub cut: bool,
    pub climbs: bool,
    /// Until it can hold on to a ladder again.
    pub lets_go: u32,
    pub swims: bool,
    pub stood: bool,
    pub turning: bool,
    /// How fast it fell at the end of the last tick.
    pub fell: f32,
    /// Since it has landed hard, for the picture.
    pub landed: u32,
    /// What its `health` had lost.
    pub wounds: f32,
    /// Until it comes back.
    pub down: u32,
    /// The lift on which it stands still, and where on that.
    pub lift: Option<Entity>,
    pub on_lift: Vec2,
    /// Of a `setback`: how long until it stands on the ground again, whether it is in water, and where it was safe.
    #[reflect(added)]
    pub slipped: u32,
    #[reflect(added)]
    pub sinks: bool,
    #[reflect(added)]
    pub safe: Vec<Safe>,
}

/// Ground on which a [`Platformer`] with a `setback` has stood, with its own place there.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Safe {
    pub at: Vec2,
    pub ground: Entity,
}

/// Something that has happened to a [`Platformer`].
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Event {
    pub who: Entity,
    pub what: What,
    /// At the feet, or at the wall for a jump off a wall.
    pub at: Vec2,
    /// How fast it was then: the harder it lands, the more dust.
    pub speed: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum What {
    Jump,
    AirJump,
    WallJump,
    /// Through a platform that is only there from above.
    Drop,
    Land,
    Turn,
    Dash,
    /// Thrown by a [`Spring`].
    Spring,
    /// Into water, or out of it.
    Splash,
    /// Onto a ladder.
    Climb,
    /// Its head has hit something above it, and `at` is inside of that: the cell of a brick, for `tiles.set(..)`.
    Bump,
    Hurt,
    /// The end: no health is left, or it fell out of the level.
    Down,
    /// It is at its [`Respawn`] again.
    Back,
    /// It has reached a new [`Respawn`].
    Respawn,
    /// It stands on the last safe ground again, after its `setback`. The fall itself was a `Hurt`.
    Setback,
}

/// What has happened in a tick: for [`show`], for the rules of the game, and `hits` for `feel/hit` and `feel/numbers`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    pub events: Vec<Event>,
    /// Those of [`Spikes`], and of a `setback`.
    pub hits: Vec<Hit>,
}

impl Told {
    /// Whether this has happened to anybody.
    pub fn has(&self, what: What) -> bool {
        self.events.iter().any(|event| event.what == what)
    }
}

/// An area in which a [`Platformer`] climbs: a ladder, a vine, a net. Several above each other are one. The `ladder` of the
/// engine is for characters in space.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Rungs {
    #[reflect(min = 0)]
    pub size: Vec2,
    pub offset: Vec2,
    /// Its upper end can be stood on, and jumped up through.
    pub top: bool,
}
impl Default for Rungs {
    fn default() -> Self {
        Self { size: Vec2::ONE, offset: Vec2::ZERO, top: true }
    }
}

/// An area of water in which a [`Platformer`] swims. Several beside or above each other are one.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Pool {
    #[reflect(min = 0)]
    pub size: Vec2,
    pub offset: Vec2,
    /// Where it carries whoever is in it, in units per second.
    pub flow: Vec2,
}
impl Default for Pool {
    fn default() -> Self {
        Self { size: Vec2::ONE, offset: Vec2::ZERO, flow: Vec2::ZERO }
    }
}

/// Throws a [`Platformer`] to where it points: up, or turned by `degrees` of its place, such as `at = { position = [3,
/// 1], degrees = -90 }` to the right. A `sprite_animation` of the same entity begins again each time.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Spring {
    #[reflect(min = 0)]
    pub size: Vec2,
    pub offset: Vec2,
    /// How high it throws, in units.
    #[reflect(min = 0)]
    pub height: f32,
    /// Ticks since it has thrown somebody, for its picture.
    #[reflect(live)]
    pub since: u32,
}
impl Default for Spring {
    fn default() -> Self {
        Self { size: Vec2::new(0.8, 0.5), offset: Vec2::new(0., -0.25), height: 6., since: 1 << 20 }
    }
}

/// Hurts a [`Platformer`] that comes against its points, which are up unless its place is turned. Without a `health`
/// one touch is the end.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Spikes {
    #[reflect(min = 0)]
    pub size: Vec2,
    pub offset: Vec2,
    #[reflect(min = 0)]
    pub harm: f32,
    /// How fast it throws whoever was hurt.
    #[reflect(min = 0)]
    pub push: f32,
}
impl Default for Spikes {
    fn default() -> Self {
        Self { size: Vec2::new(0.8, 0.45), offset: Vec2::new(0., -0.27), harm: 25., push: 11. }
    }
}

/// Where a [`Platformer`] comes back after its end, once it has been here: a flag, a lamp, a checkpoint.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Respawn {
    #[reflect(min = 0)]
    pub size: Vec2,
    pub offset: Vec2,
    /// It is the one that counts now. The step sets it, and takes it from the others.
    #[reflect(live)]
    pub on: bool,
}
impl Default for Respawn {
    fn default() -> Self {
        Self { size: Vec2::new(1., 2.), offset: Vec2::ZERO, on: false }
    }
}

/// Moves to `by` and back, and carries whoever stands on it. It needs a `collider2` or `solid = {}`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Lift {
    /// The other end, from where it is in the scene.
    pub by: Vec2,
    /// For one way.
    #[reflect(min = 0.1)]
    pub seconds: f32,
    /// How long it stays at each end.
    #[reflect(min = 0)]
    pub wait: f32,
    /// Seconds since the start. Several with other times do not go together.
    pub time: f32,
    #[reflect(memory)]
    pub home: Option<Vec2>,
}
impl Default for Lift {
    fn default() -> Self {
        Self { by: Vec2::new(0., 3.), seconds: 2., wait: 0.6, time: 0., home: None }
    }
}

/// For the picture of somebody, whose origin or pivot is at the feet: on the [`Platformer`] itself, or on a part of it.
/// It looks where that goes, gives way like something soft, and its `sprite_animation` plays what that does. Shapes and
/// everything that leans forward have to be a part.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Looks {
    /// How far it is squashed and stretched. 0 is stiff.
    #[reflect(min = 0, max = 3)]
    pub soft: f32,
    /// How many degrees it leans forward in its fastest run.
    pub lean: f32,
    /// It is drawn looking to the left.
    pub left: bool,
    /// How fast the clips `walk` and `run` go over the ground, in units per second, so that no foot slides.
    #[reflect(min = 0.01)]
    pub walk: f32,
    #[reflect(min = 0.01)]
    pub run: f32,
    /// The clips in the sheet of its picture, out of `idle walk run skid push jump flip fall land wall climb swim dash
    /// hurt die`. What is missing is shown by another one.
    pub clips: Vec<String>,
    /// How much longer it is now: 0.1 is a tenth.
    #[reflect(live)]
    pub stretch: f32,
    #[reflect(memory)]
    pub swing: f32,
}
/// All that [`Looks`] can play.
const CLIPS: [&str; 15] = [
    "idle", "walk", "run", "skid", "push", "jump", "flip", "fall", "land", "wall", "climb", "swim", "dash", "hurt",
    "die",
];
impl Default for Looks {
    fn default() -> Self {
        Self {
            soft: 1.,
            lean: 5.,
            left: false,
            walk: 1.3,
            run: 4.7,
            clips: CLIPS.map(String::from).to_vec(),
            stretch: 0.,
            swing: 0.,
        }
    }
}

/// For the `camera2` that follows a [`Platformer`]: it sees more of where that runs, and it stays calm in a jump.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Watch {
    /// So far ahead of a run it looks, in units.
    pub ahead: f32,
    /// So far above the ground on which somebody stands.
    pub above: f32,
    /// A jump up to this height does not move it.
    #[reflect(min = 0)]
    pub calm: f32,
    #[reflect(memory)]
    pub side: f32,
    /// Where the last ground was.
    #[reflect(memory)]
    pub ground: Option<f32>,
}
impl Default for Watch {
    fn default() -> Self {
        Self { ahead: 2.6, above: 2., calm: 3.6, side: 0., ground: None }
    }
}

/// Keys and gamepad: the axes `right` and `up`, and the actions `jump` and `dash`. What the game has bound already
/// stays.
pub fn keys(keys: &mut Bindings) {
    if !keys.axes().contains_key("right") {
        keys.axis("right", ["a/d", "left/right", "pad left x", "pad left/pad right"]).label("right", "Left/Right");
    }
    if !keys.axes().contains_key("up") {
        keys.axis("up", ["s/w", "down/up", "pad left y", "pad down/pad up"]).label("up", "Down/Up");
    }
    if !keys.actions().contains_key("jump") {
        keys.action("jump", ["space", "z", "pad south"]).label("jump", "Jump");
    }
    if !keys.actions().contains_key("dash") {
        keys.action("dash", ["shift", "x", "pad east", "pad right shoulder"]).label("dash", "Dash");
    }
}

impl Wish {
    /// What the player wants. `None` if that is nothing, or if nobody in the world has `player = true`.
    pub fn read(world: &World, input: &Controls) -> Option<Self> {
        world.all::<Platformer>().find(|(_, one)| one.player)?;
        let walk = Vec2::new(input.axis("right"), input.axis("up"));
        let wish = Self { walk, jump: input.held("jump"), dash: input.held("dash") };
        (wish != Self::default()).then_some(wish)
    }
    /// Let everybody with `player = true` want this in this tick.
    pub fn give(self, world: &mut World) {
        world.each::<&mut Platformer>(|_, one| {
            if one.player {
                one.wish = self;
            }
        });
    }
}

pub fn types(types: &mut Types) {
    types.add::<Platformer>().add::<Looks>().add::<Rungs>().add::<Pool>();
    types.add::<Spring>().add::<Spikes>().add::<Respawn>().add::<Lift>().add::<Watch>();
}

/// How long somebody who was hurt cannot steer, and one who jumps off a wall steers badly.
const DAZED: u32 = 16;
const KICKED: u32 = 9;
/// So long it cannot hold on to the ladder that it has jumped off.
const LETS_GO: u32 = 14;
/// From how far it feels a wall beside it.
const REACH: f32 = 0.14;
const DT: f32 = Tick::DT as f32;

fn ticks(seconds: f32) -> u32 {
    (seconds.max(0.) / DT).round() as u32
}
/// Towards another number, but no farther than this.
fn toward(from: f32, to: f32, most: f32) -> f32 {
    from + (to - from).clamp(-most.max(0.), most.max(0.))
}

/// The speeds and pulls behind a jump.
#[derive(Clone, Copy)]
struct Curve {
    /// How fast it leaves the ground.
    up: f32,
    /// How hard it is pulled down while it rises and while it falls.
    rising: f32,
    falling: f32,
    /// The same after the button was let go.
    cut: f32,
    /// Slower than that it is light, on the way up and down.
    slow_up: f32,
    slow_down: f32,
    light: f32,
    fastest: f32,
}

/// The part of its greatest speed below which somebody is light.
const SLOW: f32 = 0.3;

impl Platformer {
    /// Two pulls, one of them for the slow part around the top, that together take exactly the height and the seconds
    /// that were asked for: with the greatest speed `v`, the pull `g`, and `g * light` below `SLOW * v`,
    ///
    /// ```text
    /// seconds = v / g * a             a = 1 - SLOW  + SLOW  / light
    /// height  = v * v / (2 * g) * b   b = 1 - SLOW² + SLOW² / light
    /// ```
    fn curve(&self) -> Curve {
        let light = self.light.clamp(0.1, 1.);
        let (a, b) = (1. - SLOW + SLOW / light, 1. - SLOW * SLOW + SLOW * SLOW / light);
        let half = |seconds: f32| {
            let seconds = seconds.max(0.05);
            let speed = 2. * self.height * a / (b * seconds);
            (speed, speed * a / seconds)
        };
        let ((up, rising), (down, falling)) = (half(self.rise), half(self.fall));
        // The button is let go after a tick at the earliest, and what is gone by then is a part of the small jump.
        let (gone, left) = (up * DT - rising * DT * DT / 2., up - rising * DT);
        let cut = (left * left / (2. * (self.least - gone).max(0.05))).max(rising);
        let (slow_up, slow_down) = (up * SLOW, down * SLOW);
        Curve { up, rising, falling, cut, slow_up, slow_down, light, fastest: self.fastest.max(0.1) }
    }
}

impl Curve {
    /// How fast somebody has to start to get so high.
    fn speed_for(&self, height: f32) -> f32 {
        let slow = self.slow_up * self.slow_up;
        let within = slow / (2. * self.rising * self.light);
        if height <= within {
            return (2. * self.rising * self.light * height.max(0.)).sqrt();
        }
        (slow + 2. * self.rising * (height - within)).sqrt()
    }
    /// The one pull that leads within a tick to the same speed as all that begin and end in it.
    fn pull(&self, speed: f32, cut: bool) -> f32 {
        let (mut now, mut left) = (speed, DT);
        for _ in 0..4 {
            let (pull, until) = if now > self.slow_up {
                (if cut { self.cut } else { self.rising }, self.slow_up)
            } else if now > 0. {
                (if cut { self.cut } else { self.rising * self.light }, 0.)
            } else if now > -self.slow_down {
                (self.falling * self.light, -self.slow_down)
            } else {
                now = (now - self.falling * left).max(-self.fastest);
                break;
            };
            let needs = (now - until) / pull;
            if needs >= left {
                now -= pull * left;
                break;
            }
            (now, left) = (until, left - needs);
        }
        ((speed - now) / DT).max(0.)
    }
}

/// A rectangle in the world, turned with its entity.
struct Area {
    entity: Entity,
    middle: Vec2,
    half: Vec2,
    /// To its right and up.
    right: Vec2,
    up: Vec2,
}

impl Area {
    fn new(world: &World, entity: Entity, size: Vec2, offset: Vec2) -> Self {
        let place: Transform2D = global2(world, entity);
        let (right, up) = (place.x.normalized(), place.y.normalized());
        let half = Vec2::new(size.x * place.x.length() as f32, size.y * place.y.length() as f32) * 0.5;
        Self { entity, middle: place * offset, half, right, up }
    }
    /// Seen from its middle, along its own sides.
    fn seen(&self, point: Vec2) -> Vec2 {
        let way = point - self.middle;
        Vec2::new(way.dot(self.right) as f32, way.dot(self.up) as f32)
    }
    fn holds(&self, point: Vec2) -> bool {
        let seen = self.seen(point);
        seen.x.abs() <= self.half.x && seen.y.abs() <= self.half.y
    }
    fn touches(&self, middle: Vec2, half: Vec2) -> bool {
        let seen = self.seen(middle);
        let along = |way: Vec2| way.x.abs() * half.x + way.y.abs() * half.y;
        seen.x.abs() < self.half.x + along(self.right) && seen.y.abs() < self.half.y + along(self.up)
    }
    fn top(&self) -> f32 {
        self.middle.y + self.half.y
    }
    fn foot(&self) -> f32 {
        self.middle.y - self.half.y
    }
}

/// Whether one of them is there.
fn at(areas: &[Area], point: Vec2) -> Option<&Area> {
    areas.iter().find(|area| area.holds(point))
}
/// The upper end of all that are above each other here.
fn top_of(areas: &[Area], first: &Area, x: f32) -> f32 {
    let mut top = first.top();
    for _ in 0..areas.len() {
        let Some(next) = at(areas, Vec2::new(x, top + 0.02)).filter(|next| next.top() > top) else { break };
        top = next.top();
    }
    top
}
/// And the lower end.
fn foot_of(areas: &[Area], first: &Area, x: f32) -> f32 {
    let mut foot = first.foot();
    for _ in 0..areas.len() {
        let Some(next) = at(areas, Vec2::new(x, foot - 0.02)).filter(|next| next.foot() < foot) else { break };
        foot = next.foot();
    }
    foot
}

struct Areas {
    ladders: Vec<Area>,
    pools: Vec<Area>,
    springs: Vec<Area>,
    spikes: Vec<Area>,
    respawns: Vec<Area>,
}

impl Areas {
    fn new(world: &World) -> Self {
        let area = |entity, size, offset| Area::new(world, entity, size, offset);
        Self {
            ladders: world.all::<Rungs>().map(|(entity, one)| area(entity, one.size, one.offset)).collect(),
            pools: world.all::<Pool>().map(|(entity, one)| area(entity, one.size, one.offset)).collect(),
            springs: world.all::<Spring>().map(|(entity, one)| area(entity, one.size, one.offset)).collect(),
            spikes: world.all::<Spikes>().map(|(entity, one)| area(entity, one.size, one.offset)).collect(),
            respawns: world.all::<Respawn>().map(|(entity, one)| area(entity, one.size, one.offset)).collect(),
        }
    }
}

/// One tick for all of them, and for lifts, springs and ladders. Before `step.physics2(..)`.
#[track_caller]
pub fn step<C>(world: &mut World, step: &mut Step<C>) -> Told {
    step.system(world, "platformer").before(&["physics2"]);
    let mut told = Told::default();
    if step.is_frozen(world) {
        return told;
    }
    lifts(world);
    world.each::<&mut Spring>(|_, spring| spring.since = spring.since.saturating_add(1));
    let areas = Areas::new(world);
    ladder_ends(world, &areas.ladders);
    for who in world.having::<(&Platformer, &Character2, &Transform2)>() {
        if let Some(turn) = Turn::new(world, who, &areas) {
            turn.go(world, step, &mut told);
        }
    }
    looks(world, &told);
    watch(world);
    told
}

/// Throw somebody who was hurt by others back, by the `push` of the blows. `feel/hit` does it too.
pub fn knock(world: &mut World, hits: &[Hit]) {
    for hit in hits.iter().filter(|hit| hit.is_hurt() && hit.blow.push != Vec3::ZERO) {
        let Some(who) = hit.blow.to.filter(|who| world.has::<Platformer>(*who)) else { continue };
        let push = Vec2::new(hit.blow.push.x, hit.blow.push.y);
        let Some(body) = world.get_mut::<Character2>(who) else { continue };
        body.velocity = push;
        if let Some(one) = world.get_mut::<Platformer>(who) {
            one.daze();
        }
    }
}

/// Throw somebody up this high, in units, such as off an enemy that it has jumped on. It can dash and jump in the air
/// again.
pub fn bounce(world: &mut World, who: Entity, height: f32) {
    let Some(me) = world.get_mut::<Platformer>(who) else { return };
    let speed = me.curve().speed_for(height);
    let air_jumps = me.air_jumps;
    let notes = &mut me.notes;
    (notes.jumping, notes.cut, notes.coyote, notes.dashing, notes.climbs) = (false, false, 0, 0, false);
    (notes.can_dash, notes.air_jumps) = (true, air_jumps);
    if let Some(body) = world.get_mut::<Character2>(who) {
        (body.velocity.y, body.gravity_scale) = (speed, 1.);
        if body.on_ground {
            body.jump = speed;
        }
    }
}

/// Put somebody back to the last `respawn` at once, whole again. For a game with `back_after = 0`.
pub fn bring_back<C>(world: &mut World, step: &mut Step<C>, who: Entity) {
    let Some(one) = world.get_mut::<Platformer>(who) else { return };
    let player = one.player;
    one.notes = Notes { stood: true, ..Notes::default() };
    (one.doing, one.wish) = (Doing::Stand, Wish::default());
    let Some(back) = one.back else { return };
    if let Some(body) = world.get_mut::<Character2>(who) {
        (body.velocity, body.walk, body.gravity_scale) = (Vec2::ZERO, Vec2::ZERO, 1.);
    }
    if let Some(health) = world.get_mut::<Health>(who) {
        (health.lost, health.safe) = (0., health.mercy.max(60));
    }
    move_to(world, step, who, back, player);
}

impl Platformer {
    /// Nobody steers it for a moment.
    fn daze(&mut self) {
        let notes = &mut self.notes;
        (notes.dazed, notes.dashing, notes.jumping, notes.climbs) = (DAZED, 0, false, false);
        (notes.coyote, notes.jump_buffer, notes.dash_buffer) = (0, 0, 0);
    }
}

/// They get the speed that brings them in this tick to where they have to be, so that the physics carries others.
fn lifts(world: &mut World) {
    for entity in world.having::<(&Lift, &Transform2)>() {
        let kinematic = world.get::<Body2>(entity).is_some_and(|body| body.kind == BodyKind::Kinematic);
        if !kinematic {
            world.insert(entity, Body2::kinematic());
        }
    }
    // How far each has come in the last tick, and how far it goes in this one.
    let mut moves = Vec::new();
    world.each::<(&mut Lift, &Transform2, &mut Body2)>(|entity, (lift, place, body)| {
        let home = *lift.home.get_or_insert(place.position);
        lift.time += DT;
        let (way, wait) = (lift.seconds.max(0.1), lift.wait.max(0.));
        let round = lift.time % (2. * (way + wait));
        let share = match round {
            _ if round < way => round / way,
            _ if round < way + wait => 1.,
            _ if round < 2. * way + wait => 1. - (round - way - wait) / way,
            _ => 0.,
        };
        let eased = share * share * (3. - 2. * share);
        let way = home + lift.by * f64::from(eased) - place.position;
        moves.push((entity, body.velocity * Tick::DT, way));
        body.velocity = way / Tick::DT;
    });
    hold_on(world, &moves);
}

/// Whoever stands still on a lift keeps his place on it. Who has only a foot on it stands on its corner with a round sole,
/// and each tick would push him off a little: the physics lets him down to where the lift was before it moved, and then
/// the lift comes into his feet. On its way down a lift that is only there from above would let him through.
fn hold_on(world: &mut World, moves: &[(Entity, Vec2, Vec2)]) {
    for who in world.having::<(&Platformer, &Character2, &Transform2)>() {
        let Some((me, body)) = world.get::<Platformer>(who).zip(world.get::<Character2>(who)) else { continue };
        let ride = moves.iter().find(|(lift, ..)| body.on_ground && body.ground == Some(*lift)).copied();
        let still = me.wish.walk.x == 0. && me.notes.dashing == 0 && body.velocity.length() < 0.01;
        let (known, kept) = (me.notes.lift, me.notes.on_lift);
        let at = |entity| world.get::<Transform2>(entity).map_or(Vec2::ZERO, |place| place.position);
        let (mut lift, mut is, mut to) = (None, Vec2::ZERO, None);
        if let Some((entity, was, goes)) = ride {
            let down = |way: Vec2| Vec2::new(0., -way.y.min(0.));
            if still {
                lift = Some(entity);
                is = at(who) - at(entity) + Vec2::new(0., was.y);
                // Somebody or something can still push him.
                if known == lift && (is - kept).length() < 0.05 + was.length() {
                    is = kept;
                    // Only its upper side holds him, no corner that is too oblique. One that goes fast to the side needs a
                    // little more of his foot, and must not come into it from the side.
                    let mut above = 0.;
                    if goes.x.abs() > 1e-4 && is_one_way(world, entity) {
                        let room = (0.6 * size_of(world, who).1.x - goes.x.abs()).max(0.);
                        let [left, right] = sides_of(world, entity).unwrap_or([-1e6, 1e6]);
                        is.x += (is.x.clamp(left - room, (right + room).max(left - room)) - is.x).clamp(-0.03, 0.03);
                        above = goes.x.abs() * 0.8;
                    }
                    to = Some(at(entity) + is + down(goes) + Vec2::new(0., above));
                }
            } else if goes.y < was.y.min(0.) {
                to = Some(at(who) + down(goes) - down(was));
            }
        }
        if let Some((place, to)) = world.get_mut::<Transform2>(who).zip(to) {
            place.position = to;
        }
        if let Some(me) = world.get_mut::<Platformer>(who).filter(|_| (known, kept) != (lift, is)) {
            (me.notes.lift, me.notes.on_lift) = (lift, is);
        }
    }
}

/// The upper end of a ladder holds whoever comes from above.
fn ladder_ends(world: &mut World, ladders: &[Area]) {
    const THICK: f32 = 0.1;
    for area in ladders {
        let above = area.middle + Vec2::new(0., area.half.y + 0.02);
        let Some(ladder) = world.get::<Rungs>(area.entity) else { continue };
        if !ladder.top || world.has::<Collider2>(area.entity) || at(ladders, above).is_some() {
            continue;
        }
        let offset = ladder.offset + Vec2::new(0., (ladder.size.y - THICK) * 0.5);
        let end = Collider2::rect(Vec2::new(ladder.size.x, THICK)).at(offset).one_way();
        world.insert(area.entity, end);
    }
}

/// Where the left and the right end of a lift are from its origin, whether it is one box or has tiles.
fn sides_of(world: &World, lift: Entity) -> Option<[f32; 2]> {
    let collider = world.get::<Collider2>(lift)?;
    let sides = |solid: &Solid, x: f32| match solid {
        Solid::Box { size } => Some([x - size.x * 0.5, x + size.x * 0.5]),
        _ => None,
    };
    let both = |a: [f32; 2], b: [f32; 2]| [a[0].min(b[0]), a[1].max(b[1])];
    let x = collider.offset.x;
    match &collider.shape {
        Solid::Compound { parts } => parts.iter().filter_map(|part| sides(&part.shape, x + part.offset.x)).reduce(both),
        one => sides(one, x),
    }
}

/// The middle of the collider from the origin of the entity, and half of its size.
fn size_of(world: &World, who: Entity) -> (Vec2, Vec2) {
    // Without one the physics takes a capsule for a person.
    let Some(collider) = world.get::<Collider2>(who) else { return (Vec2::ZERO, Vec2::new(0.3, 0.9)) };
    let (middle, half) = match &collider.shape {
        Solid::Box { size } => (Vec2::ZERO, *size * 0.5),
        Solid::Ball { radius } => (Vec2::ZERO, Vec2::splat(*radius)),
        Solid::Capsule { radius, height } => (Vec2::ZERO, Vec2::new(*radius, height * 0.5)),
        Solid::Hull { points } if !points.is_empty() => {
            let low = points.iter().fold(Vec2::INF, |low, point| low.min(*point));
            let high = points.iter().fold(-Vec2::INF, |high, point| high.max(*point));
            ((low + high) * 0.5, (high - low) * 0.5)
        }
        _ => (Vec2::ZERO, Vec2::new(0.3, 0.9)),
    };
    let scale = world.get::<Transform2>(who).map_or(Vec2::ONE, |place| place.scale.abs());
    ((collider.offset + middle) * scale, half * scale)
}

/// One of them on its way through one tick.
struct Turn<'a> {
    who: Entity,
    me: Platformer,
    body: Character2,
    areas: &'a Areas,
    curve: Curve,
    /// The middle of its collider, and half of its size.
    at: Vec2,
    half: Vec2,
    wish: Wish,
}

impl<'a> Turn<'a> {
    fn new(world: &World, who: Entity, areas: &'a Areas) -> Option<Self> {
        let mut me = world.get::<Platformer>(who)?.clone();
        let body = world.get::<Character2>(who)?.clone();
        let place = world.get::<Transform2>(who)?.position;
        let (offset, half) = size_of(world, who);
        let mut wish = std::mem::take(&mut me.wish);
        wish.walk = wish.walk.clamp(-Vec2::ONE, Vec2::ONE);
        me.back.get_or_insert(place);
        let curve = me.curve();
        Some(Self { who, me, body, areas, curve, at: place + offset, half, wish })
    }

    fn feet(&self) -> Vec2 {
        self.at - Vec2::new(0., self.half.y)
    }
    fn tell(&self, told: &mut Told, what: What, speed: f32) {
        told.events.push(Event { who: self.who, what, at: self.feet(), speed });
    }

    fn go<C>(mut self, world: &mut World, step: &mut Step<C>, told: &mut Told) {
        self.body.corner = self.me.corner;
        self.body.reach = if self.me.walls { REACH } else { 0. };
        self.count();
        let (lost, is_down) = world.get::<Health>(self.who).map_or((0., false), |one| (one.lost, one.is_down()));
        if lost > self.me.notes.wounds && self.me.notes.dazed == 0 {
            self.me.daze();
        }
        self.me.notes.wounds = lost;
        let mut out = self.at.y < self.me.lost;
        if out && !is_down && self.me.notes.down == 0 && self.me.setback.is_some() {
            out = false;
            if self.me.notes.slipped == 0 {
                self.slip(world, "pit", told);
            }
        }
        let back_after = if self.me.player { self.me.back_after } else { 0. };
        if (out || is_down) && self.me.notes.down == 0 {
            self.end(told);
        } else if back_after <= 0. && !out && !is_down {
            self.me.notes.down = 0;
        }
        if self.me.notes.down > 0 {
            if back_after > 0. {
                self.me.notes.down -= 1;
                if self.me.notes.down == 0 {
                    let who = self.who;
                    world.insert(who, self.me);
                    bring_back(world, step, who);
                    let place = world.get::<Transform2>(who).map_or(Vec2::ZERO, |place| place.position);
                    let (offset, half) = size_of(world, who);
                    let at = place + offset - Vec2::new(0., half.y);
                    told.events.push(Event { who, what: What::Back, at, speed: 0. });
                    return;
                }
            }
            self.lie(out);
            return self.write(world);
        }
        if self.me.notes.slipped > 0 {
            return self.set_back(world, step, told);
        }
        if self.me.notes.dazed > 0 {
            self.me.notes.dazed -= 1;
            self.wish = Wish::default();
        }
        self.land(told);
        if !self.dash(told) && !self.climb(world, told) && !self.swim(world, told) {
            self.walk(world, told);
        }
        self.throw(world, told);
        self.reach(world, told);
        if self.me.setback.is_none() {
            self.hurt(world, told);
        } else if let Some(kind) = self.peril(world, step) {
            self.slip(world, kind, told);
        } else {
            self.remember(world, step);
        }
        self.fall();
        self.write(world);
    }

    fn write(self, world: &mut World) {
        world.insert(self.who, self.me);
        world.insert(self.who, self.body);
    }

    /// Time passes for all that waits, and new presses are noted.
    fn count(&mut self) {
        let (jump, dash) = (self.wish.jump, self.wish.dash);
        let buffer = ticks(self.me.buffer).max(1);
        let notes = &mut self.me.notes;
        for left in [&mut notes.kicked, &mut notes.dash_rest, &mut notes.lets_go, &mut notes.wall, &mut notes.landed] {
            *left = left.saturating_sub(1);
        }
        let after = |pressed: bool, left: u32| if pressed { buffer } else { left.saturating_sub(1) };
        notes.jump_buffer = after(jump && !notes.jump, notes.jump_buffer);
        notes.dash_buffer = after(dash && !notes.dash, notes.dash_buffer);
        (notes.jump, notes.dash) = (jump, dash);
        notes.cut |= notes.jumping && !jump;
    }

    /// What the last step of the physics has brought: ground, and walls beside it.
    fn land(&mut self, told: &mut Told) {
        let stands = self.body.on_ground;
        let fell = self.me.notes.fell;
        if stands {
            if !self.me.notes.stood && !self.me.notes.swims && fell > 2.5 {
                self.tell(told, What::Land, fell);
                self.me.notes.landed = if fell > 7. { 14 } else { 0 };
            }
            let coyote = ticks(self.me.coyote);
            let notes = &mut self.me.notes;
            (notes.coyote, notes.air_jumps, notes.can_dash) = (coyote, self.me.air_jumps, true);
            (notes.jumping, notes.cut, notes.wall, notes.kicked) = (false, false, 0, 0);
        } else {
            let rose = -self.me.notes.fell;
            if rose > 2. && self.body.velocity.y <= 0.1 && self.me.notes.dazed == 0 {
                let at = self.at + Vec2::new(0., self.half.y + 0.1);
                told.events.push(Event { who: self.who, what: What::Bump, at, speed: rose });
            }
            // One tick has passed already when it is noticed.
            self.me.notes.coyote = self.me.notes.coyote.saturating_sub(1);
            if let Some(away) = self.body.wall.filter(|_| self.me.walls) {
                (self.me.notes.wall, self.me.notes.wall_side) = (ticks(self.me.coyote).max(1), away.x.signum());
            }
        }
        self.me.notes.stood = stands;
    }

    /// Leave the ground, a wall or the air with this speed upwards.
    fn leap(&mut self, speed: f32) {
        if self.body.on_ground {
            self.body.jump = speed;
        }
        self.body.velocity.y = speed;
        let notes = &mut self.me.notes;
        (notes.jump_buffer, notes.coyote, notes.wall, notes.landed) = (0, 0, 0, 0);
        // Whoever has let go of the button before the ground gets the small jump.
        (notes.jumping, notes.cut) = (true, !self.wish.jump);
        self.me.doing = Doing::Jump;
    }

    /// Whether it dashes in this tick.
    fn dash(&mut self, told: &mut Told) -> bool {
        let notes = &self.me.notes;
        let ready = self.me.dash && notes.can_dash && notes.dash_rest == 0 && notes.dazed == 0;
        if notes.dashing == 0 {
            if !ready || notes.dash_buffer == 0 {
                return false;
            }
            self.begin_dash(told);
        }
        let speed = self.me.dash_length / (ticks(self.me.dash_seconds).max(1) as f32 * DT);
        let way = self.me.notes.dash_way;
        let ground = self.me.notes.stood || self.me.notes.coyote > 0;
        // A jump out of a dash along the ground takes its speed along.
        if self.me.notes.jump_buffer > 0 && ground {
            self.end_dash();
            self.body.velocity.x = way.x * speed * 0.85;
            self.body.gravity_scale = 1.;
            self.leap(self.curve.up);
            self.tell(told, What::Jump, self.curve.up);
            return true;
        }
        if self.me.notes.dashing == 1 {
            self.end_dash();
            self.body.gravity_scale = 1.;
            self.body.velocity = Vec2::new(way.x * speed.min(self.me.speed), way.y * speed * 0.4);
            self.body.walk = Vec2::new(self.wish.walk.x * self.me.speed, 0.);
            return true;
        }
        self.me.notes.dashing -= 1;
        self.me.doing = Doing::Dash;
        // Along the ground it follows slopes, and in the air nothing pulls it down.
        let along = self.body.on_ground && way.y == 0.;
        self.body.gravity_scale = if along { 1. } else { 0. };
        self.body.walk = way * f64::from(speed);
        self.body.velocity = self.body.walk;
        (self.body.acceleration, self.body.air_acceleration) = (1e4, 1e4);
        true
    }
    fn begin_dash(&mut self, told: &mut Told) {
        let aim = self.wish.walk;
        let mut way = Vec2::new(self.me.looks, 0.);
        if aim.length() > 0.3 {
            // One of eight directions.
            let side = |part: f32| if f64::from(part.abs()) > aim.length() * 0.38 { part.signum() } else { 0. };
            way = Vec2::new(side(aim.x), side(aim.y));
        }
        if self.body.on_ground && way.y < 0. {
            way = Vec2::new(if way.x == 0. { self.me.looks } else { way.x }, 0.);
        }
        if way.x != 0. {
            self.me.looks = way.x.signum();
        }
        let count = ticks(self.me.dash_seconds).max(1) + 1;
        let notes = &mut self.me.notes;
        (notes.dash_way, notes.dashing, notes.dash_buffer) = (way.normalized(), count, 0);
        (notes.can_dash, notes.jumping, notes.climbs, notes.swims) = (false, false, false, false);
        self.tell(told, What::Dash, self.me.dash_length / self.me.dash_seconds);
    }
    fn end_dash(&mut self) {
        (self.me.notes.dashing, self.me.notes.dash_rest) = (0, ticks(self.me.dash_rest));
    }

    /// Whether it is on a ladder in this tick.
    fn climb(&mut self, world: &World, told: &mut Told) -> bool {
        let ladders = &self.areas.ladders;
        let (up, feet) = (self.wish.walk.y, self.feet());
        let over = |up: f32| at(ladders, feet + Vec2::new(0., up));
        // At its upper end only the feet are still on it.
        let here = at(ladders, self.at).or_else(|| over(0.1)).or_else(|| over(0.).filter(|_| !self.body.on_ground));
        let below = at(ladders, feet - Vec2::new(0., 0.12)).filter(|_| self.body.on_ground);
        if !self.me.notes.climbs {
            let wants = up > 0.5 && here.is_some() && !self.is_at_end(here, feet) || up < -0.5 && below.is_some();
            if !wants || self.me.notes.lets_go > 0 || self.me.notes.dazed > 0 {
                return false;
            }
        }
        let Some(ladder) = here.or(below) else {
            self.me.notes.climbs = false;
            return false;
        };
        let top = top_of(ladders, ladder, self.at.x);
        let free = (ladder.half.x - 0.5).max(0.);
        let is_low = self.body.on_ground || feet.y < foot_of(ladders, ladder, self.at.x) + 0.4;
        if self.me.notes.climbs && is_low && up.abs() < 0.3 && self.wish.walk.x.abs() > 0.3 {
            // At its foot, to the side: it walks away.
            self.me.notes.climbs = false;
            return false;
        }
        if self.me.notes.jump_buffer > 0 && self.me.notes.climbs {
            self.me.notes.climbs = false;
            self.me.notes.lets_go = LETS_GO;
            self.body.gravity_scale = 1.;
            if up < -0.5 {
                self.me.notes.jump_buffer = 0;
                return false;
            }
            self.body.velocity.x = self.wish.walk.x * self.me.speed;
            self.leap(self.curve.speed_for(self.me.height * 0.6));
            self.tell(told, What::Jump, self.body.velocity.y);
            return true;
        }
        // To the middle of a narrow one, and anywhere on a net.
        let goal = self.at.x.clamp(ladder.middle.x - free, ladder.middle.x + free);
        let off = goal - self.at.x;
        let ease = (off / DT).clamp(-self.me.climb * 1.5, self.me.climb * 1.5);
        if self.body.on_ground && up < 0. {
            // Down from its upper end, once it is over the hole, or already on the ground below.
            let through = self.body.ground.is_some_and(|ground| is_one_way(world, ground));
            // Where the ladder goes on above the hole, the edge of that can hold it beside the middle.
            let held = below.is_some() && off.abs() >= 0.06;
            if !through && !held {
                self.me.notes.climbs = false;
                return false;
            }
            self.body.drop = through && off.abs() < 0.06;
            self.body.walk = Vec2::new(ease, 0.);
            self.body.velocity = Vec2::new(ease, 0.);
        } else {
            let side = if free > 0. { self.wish.walk.x * self.me.climb * 0.8 } else { 0. };
            let mut rise = up * self.me.climb;
            // Its upper end is where the feet are, or the hands if nobody can stand there.
            let ends = world.get::<Rungs>(ladder.entity).is_none_or(|ladder| ladder.top);
            let room = top - if ends { feet.y - 0.03 } else { self.at.y };
            let arrives = rise * DT >= room;
            if arrives {
                rise = room.max(0.) / DT;
            }
            self.body.gravity_scale = 0.;
            self.body.walk = Vec2::new(ease + side, rise);
            self.body.velocity = self.body.walk;
            (self.body.acceleration, self.body.air_acceleration) = (1e4, 1e4);
            if arrives && ends {
                // It stands in the next tick.
                self.me.notes.climbs = false;
                self.me.doing = Doing::Climb;
                return true;
            }
        }
        if self.me.doing != Doing::Climb {
            self.tell(told, What::Climb, 0.);
        }
        let notes = &mut self.me.notes;
        (notes.climbs, notes.jumping, notes.swims, notes.fell) = (true, false, false, 0.);
        (notes.can_dash, notes.air_jumps) = (true, self.me.air_jumps);
        self.me.doing = Doing::Climb;
        true
    }
    /// It stands at the upper end already.
    fn is_at_end(&self, ladder: Option<&Area>, feet: Vec2) -> bool {
        ladder.is_some_and(|ladder| feet.y > top_of(&self.areas.ladders, ladder, self.at.x) - 0.05)
    }

    /// Whether it swims in this tick.
    fn swim(&mut self, world: &World, told: &mut Told) -> bool {
        /// So deep its middle is below the surface when it only floats.
        const FLOATS: f32 = 0.12;
        let pools = &self.areas.pools;
        // Whoever swims already stays in it with a little less.
        let depth = if self.me.notes.swims { 0. } else { 0.1 };
        let Some(pool) = at(pools, self.at + Vec2::new(0., depth)) else {
            if std::mem::take(&mut self.me.notes.swims) {
                self.body.gravity_scale = 1.;
                self.tell(told, What::Splash, self.body.velocity.y);
            }
            return false;
        };
        if !self.me.notes.swims {
            self.tell(told, What::Splash, self.body.velocity.length() as f32);
            self.me.notes.swims = true;
            // Water stops most of a fall.
            self.body.velocity *= 0.45;
        }
        let under = top_of(pools, pool, self.at.x) - self.at.y;
        let notes = &mut self.me.notes;
        (notes.can_dash, notes.air_jumps, notes.jumping, notes.kicked) = (true, self.me.air_jumps, false, 0);
        self.me.doing = Doing::Swim;
        self.face();
        if self.me.notes.jump_buffer > 0 && under < 0.7 {
            // Out of the water, as high as onto the shore.
            self.me.notes.swims = false;
            self.body.gravity_scale = 1.;
            self.body.velocity.x = self.wish.walk.x * self.me.speed;
            self.leap(self.curve.speed_for(self.me.height * 0.75));
            self.tell(told, What::Splash, self.body.velocity.y);
            return true;
        }
        let mut way = self.wish.walk.limit_length(1.) * f64::from(self.me.swim);
        if std::mem::take(&mut self.me.notes.jump_buffer) > 0 {
            self.body.velocity.y = self.me.swim * 1.5;
        }
        if self.wish.walk.y == 0. {
            // Slowly up, and at the surface it stays.
            way.y = ((under - FLOATS) * 5.).clamp(-1., 1.) * self.me.swim * 0.3;
        }
        // No higher than the surface.
        way.y = way.y.min((under - FLOATS * 0.5) / (DT * 6.));
        let flow = world.get::<Pool>(pool.entity).map_or(Vec2::ZERO, |pool| pool.flow);
        self.body.gravity_scale = 0.;
        self.body.walk = way + flow;
        let rate = self.me.swim / 0.22;
        (self.body.acceleration, self.body.air_acceleration) = (rate, rate);
        true
    }

    fn face(&mut self) {
        if self.wish.walk.x != 0. {
            self.me.looks = self.wish.walk.x.signum();
        }
    }

    /// On the ground and in the air.
    fn walk(&mut self, world: &World, told: &mut Told) {
        let stands = self.body.on_ground;
        self.body.gravity_scale = 1.;
        if self.me.doing == Doing::Climb {
            // The hands let go of the ladder, and its speed was only theirs.
            self.body.velocity.y = self.body.velocity.y.min(0.);
        }
        let (wanted, now) = (self.wish.walk.x * self.me.speed, self.body.velocity.x);
        let per = |seconds: f32| self.me.speed / seconds.max(DT);
        let back = wanted * now < 0.;
        let mut rate = match () {
            () if wanted == 0. => per(self.me.stop),
            () if back => per(self.me.turn),
            // Faster than it can run, after a dash or off a lift: that is not taken away at once.
            () if now.abs() > wanted.abs() + 0.05 => per(self.me.stop) * 0.4,
            () => per(self.me.start),
        };
        if !stands {
            rate *= if wanted == 0. { self.me.air * 0.6 } else { self.me.air };
        }
        if self.me.notes.kicked > 0 {
            rate *= 0.15;
        }
        if self.me.notes.dazed > 0 {
            rate *= if stands { 0.4 } else { 0.05 };
        }
        self.body.walk = Vec2::new(wanted, 0.);
        (self.body.acceleration, self.body.air_acceleration) = (rate, rate);
        if self.me.notes.kicked == 0 {
            self.face();
        }

        let against = |away: Vec2| wanted * away.x < 0.;
        let slides = self.me.walls && !stands && self.body.wall.is_some_and(against) && self.body.velocity.y <= 0.;
        self.me.doing = match () {
            () if self.me.notes.dazed > 0 => Doing::Hurt,
            () if slides => Doing::Slide,
            () if !stands && self.body.velocity.y > 0. => Doing::Jump,
            () if !stands => Doing::Fall,
            () if back && now.abs() > self.me.speed * 0.25 => Doing::Turn,
            () if self.body.wall.is_some_and(against) => Doing::Push,
            () if now.abs() > 0.15 || wanted != 0. => Doing::Run,
            () => Doing::Stand,
        };
        let turning = self.me.doing == Doing::Turn;
        if turning && !self.me.notes.turning {
            self.tell(told, What::Turn, now.abs());
        }
        self.me.notes.turning = turning;
        if slides {
            // The hands need a moment to hold.
            self.body.velocity.y = toward(self.body.velocity.y, -self.me.slide, 90. * DT).min(0.);
            self.me.looks = wanted.signum();
        }
        self.jump(world, told);
    }

    fn jump(&mut self, world: &World, told: &mut Told) {
        let notes = &self.me.notes;
        if notes.jump_buffer == 0 || notes.dazed > 0 {
            return;
        }
        let up = self.curve.up;
        if self.body.on_ground
            && self.wish.walk.y < -0.5
            && self.body.ground.is_some_and(|ground| is_one_way(world, ground))
        {
            self.body.drop = true;
            (self.me.notes.jump_buffer, self.me.notes.coyote) = (0, 0);
            self.tell(told, What::Drop, 0.);
        } else if self.body.on_ground || notes.coyote > 0 {
            self.leap(up);
            self.tell(told, What::Jump, up);
        } else if self.me.walls && notes.wall > 0 {
            let away = notes.wall_side;
            self.leap(up);
            self.body.velocity.x = away * self.me.kick;
            (self.me.looks, self.me.notes.kicked) = (away, KICKED);
            let at = self.at - Vec2::new(away * self.half.x, self.half.y * 0.5);
            told.events.push(Event { who: self.who, what: What::WallJump, at, speed: up });
        } else if notes.air_jumps > 0 {
            self.me.notes.air_jumps -= 1;
            let speed = self.curve.speed_for(self.me.air_height);
            self.leap(speed);
            // At once to where it wants, which is what a jump in the air is for.
            if self.wish.walk.x * self.body.velocity.x < 0. {
                self.body.velocity.x = 0.;
            }
            self.tell(told, What::AirJump, speed);
        }
    }

    /// Springs that it comes onto.
    fn throw(&mut self, world: &mut World, told: &mut Told) {
        for area in &self.areas.springs {
            let against = self.body.velocity.dot(area.up) < 1.;
            if !against || !area.touches(self.at, self.half) {
                continue;
            }
            let Some(spring) = world.get_mut::<Spring>(area.entity) else { continue };
            // It cannot throw again before it has let go.
            if spring.since < 6 {
                continue;
            }
            spring.since = 0;
            let speed = self.curve.speed_for(spring.height);
            if let Some(animation) = world.get_mut::<SpriteAnimation>(area.entity) {
                animation.restart(&animation.clip.clone());
            }
            let steep = area.up.y > 0.9;
            self.body.velocity = match steep {
                true => Vec2::new(self.body.velocity.x, speed),
                false => area.up * f64::from(speed),
            };
            if self.body.on_ground && self.body.velocity.y <= 0. {
                self.body.velocity.y = speed * 0.2;
            }
            self.body.gravity_scale = 1.;
            let notes = &mut self.me.notes;
            (notes.jumping, notes.cut, notes.coyote, notes.dashing, notes.climbs) = (false, false, 0, 0, false);
            (notes.can_dash, notes.air_jumps) = (true, self.me.air_jumps);
            notes.kicked = if steep { 0 } else { KICKED * 2 };
            self.me.doing = Doing::Jump;
            self.tell(told, What::Spring, speed);
        }
    }

    fn reach(&mut self, world: &mut World, told: &mut Told) {
        let areas = self.areas;
        let Some(new) = areas.respawns.iter().find(|area| area.touches(self.at, self.half)) else { return };
        if !self.me.player || world.get::<Respawn>(new.entity).is_none_or(|one| one.on) {
            return;
        }
        for area in &areas.respawns {
            if let Some(one) = world.get_mut::<Respawn>(area.entity) {
                one.on = area.entity == new.entity;
            }
        }
        // Where its feet are on the ground of the area.
        let low = new.middle.y - new.half.y;
        let origin = world.get::<Transform2>(self.who).map_or(self.at, |place| place.position) - self.at;
        self.me.back = Some(Vec2::new(new.middle.x, low + self.half.y + 0.02) + origin);
        self.tell(told, What::Respawn, 0.);
    }

    /// Spikes that it comes against.
    fn hurt(&mut self, world: &mut World, told: &mut Told) {
        if self.me.notes.dazed > 0 {
            return;
        }
        // A little less than its collider, because nobody likes to be hurt by what only seems near.
        let half = self.half - Vec2::splat(0.08);
        let areas = self.areas;
        let against = |area: &&Area| self.body.velocity.dot(area.up) < 0.5 && area.touches(self.at, half);
        let Some(area) = areas.spikes.iter().find(against) else { return };
        let Some(Spikes { harm, push, .. }) = world.get::<Spikes>(area.entity).cloned() else { return };
        if !world.has::<Health>(self.who) {
            return self.end(told);
        }
        // Away from the points, and back to where it came from.
        let back = if self.body.velocity.x.abs() > 0.5 { -self.body.velocity.x.signum() } else { -self.me.looks };
        let along = area.right * f64::from(back * area.right.x.signum() * 0.5);
        let push = (area.up + along).normalized() * f64::from(push);
        let hit = health::hurt(
            world,
            Blow {
                to: Some(self.who),
                by: Some(area.entity),
                harm,
                kind: "spikes".into(),
                at: Vec3::new(self.at.x, self.at.y - self.half.y * 0.6, 0.),
                push: Vec3::new(push.x, push.y, 0.),
            },
        );
        if !hit.is_hurt() {
            return;
        }
        self.me.daze();
        self.me.notes.wounds = world.get::<Health>(self.who).map_or(0., |health| health.lost);
        (self.body.velocity, self.body.gravity_scale) = (push, 1.);
        self.me.doing = Doing::Hurt;
        self.tell(told, What::Hurt, hit.taken);
        told.hits.push(hit);
    }

    /// Its end begins.
    fn end(&mut self, told: &mut Told) {
        self.me.daze();
        (self.me.notes.dazed, self.me.notes.slipped) = (0, 0);
        self.me.notes.down = ticks(self.me.back_after).max(1);
        self.me.doing = Doing::Down;
        self.body.gravity_scale = 1.;
        self.body.velocity = Vec2::new(self.body.velocity.x * 0.3, self.body.velocity.y.clamp(0., 6.));
        self.tell(told, What::Down, 0.);
    }
    /// It lies there, or has fallen out of the level and waits.
    fn lie(&mut self, out: bool) {
        self.me.doing = Doing::Down;
        self.body.walk = Vec2::ZERO;
        let rate = self.me.speed / 0.4;
        (self.body.acceleration, self.body.air_acceleration) = (rate, rate * 0.3);
        self.body.gravity_scale = if out { 0. } else { 1. };
        if out {
            self.body.velocity = Vec2::ZERO;
        }
        self.fall();
    }

    /// The pull of this tick, from the speed with which it begins.
    fn fall(&mut self) {
        let mut speed = self.body.velocity.y.max(-self.curve.fastest);
        if self.body.on_ground && speed <= 0. {
            speed = 0.;
        }
        if self.body.gravity_scale == 0. {
            self.me.notes.fell = 0.;
            return;
        }
        self.body.velocity.y = speed;
        let cut = self.me.notes.jumping && self.me.notes.cut;
        let mut pull = self.curve.pull(speed, cut);
        if self.me.doing == Doing::Slide {
            pull = pull.min(((speed + self.me.slide) / DT).max(0.));
        }
        self.body.gravity = Some(pull);
        self.me.notes.fell = if self.body.on_ground { 0. } else { pull * DT - speed };
    }
}

/// How long somebody is gone who has fallen into something, in ticks.
const SLIPPED: u32 = 26;
/// No enemy is nearer than that to safe ground.
const APART: Vec2 = Vec2::new(4., 2.5);

/// The `setback`: into the water, and on the last safe ground again.
impl Turn<'_> {
    /// What it has fallen into.
    fn peril<C>(&self, world: &World, step: &Step<C>) -> Option<&'static str> {
        let half = self.half - Vec2::splat(0.08);
        let against = |area: &Area| self.body.velocity.dot(area.up) < 0.5 && area.touches(self.at, half);
        if self.areas.spikes.iter().any(against) {
            return Some("spikes");
        }
        // It has to be in there with a good part of itself: nobody likes to be hurt by what only seems near.
        let inside = |tag: &str, deep: f32, side: f32| {
            let low = self.feet() + Vec2::new(side * self.half.x * 0.5, deep);
            let high = low + Vec2::new(0., 2. * (self.half.y - deep));
            let falls = self.body.velocity.y < 0.5;
            falls && step.is_tagged(world, low, tag) || !falls && step.is_tagged(world, high, tag)
        };
        let is_in = |tag: &str, deep: f32| inside(tag, deep, -1.) && inside(tag, deep, 1.);
        if inside("spikes", 0.55, -1.) || inside("spikes", 0.55, 1.) {
            return Some("spikes");
        }
        let swims = self.me.notes.swims || at(&self.areas.pools, self.at).is_some();
        ["water", "lava"].into_iter().find(|tag| !swims && is_in(tag, 0.8))
    }

    /// Remember this place if it is safe. Not in each tick, because the level may be large.
    fn remember<C>(&mut self, world: &World, step: &Step<C>) {
        let Some(ground) = self.body.ground.filter(|_| self.body.on_ground && self.me.notes.dazed == 0) else { return };
        let Some(place) = world.get::<Transform2>(self.who).map(|place| place.position) else { return };
        let known = &self.me.notes.safe;
        if known.last().is_some_and(|safe| safe.at.distance_to(place) < 0.75) {
            return;
        }
        let moves = world.get::<Body2>(ground).is_some_and(|body| body.kind != BodyKind::Fixed);
        let near = |x: f32, y: f32| self.feet() + Vec2::new(x, y);
        let perils = |at: Vec2| {
            ["spikes", "water", "lava"].iter().any(|tag| step.is_tagged(world, at, tag))
                || self.areas.spikes.iter().any(|area| area.touches(at, Vec2::new(0.3, 0.3)))
        };
        let is_safe = !moves
            && [-0.8, 0.8].into_iter().all(|x| is_ground(world, ground, near(x, -0.1)))
            && ![-1.2, 0., 1.2].into_iter().any(|x| perils(near(x, 0.3)))
            && !self.is_near_enemy(world, place);
        if is_safe {
            let known = &mut self.me.notes.safe;
            known.push(Safe { at: place, ground });
            // Some more, for when an enemy has come to the last one.
            if known.len() > 12 {
                known.remove(0);
            }
        }
    }
    fn is_near_enemy(&self, world: &World, place: Vec2) -> bool {
        world.all::<Health>().any(|(other, health)| {
            let is_enemy =
                !health.is_down() && world.has::<Character2>(other) && !health::are_friends(world, self.who, other);
            let off = world.get::<Transform2>(other).filter(|_| is_enemy).map(|other| (other.position - place).abs());
            off.is_some_and(|off| off.x < APART.x && off.y < APART.y)
        })
    }

    /// It falls into something: that costs its `setback`, and for a moment it is out of the game.
    fn slip(&mut self, world: &mut World, kind: &str, told: &mut Told) {
        let speed = self.body.velocity.length() as f32;
        let at = Vec3::new(self.at.x, self.at.y - self.half.y * 0.6, 0.);
        let (to, harm) = (Some(self.who), self.me.setback.unwrap_or(0.));
        let hit = health::hurt(world, Blow { to, harm, kind: kind.into(), at, ..Blow::default() });
        self.me.daze();
        self.me.notes.dazed = 0;
        (self.me.notes.slipped, self.me.notes.sinks) = (SLIPPED, kind == "water" || kind == "lava");
        (self.body.velocity, self.body.gravity_scale) = (Vec2::ZERO, 0.);
        self.me.doing = Doing::Hurt;
        if self.me.notes.sinks {
            self.tell(told, What::Splash, speed);
        }
        self.tell(told, What::Hurt, hit.taken);
        let health = world.get::<Health>(self.who);
        self.me.notes.wounds = health.map_or(0., |health| health.lost);
        let is_down = health.is_some_and(Health::is_down);
        if hit.is_hurt() {
            told.hits.push(hit);
        }
        if is_down {
            self.end(told);
        }
    }

    /// The moment after that, and the way back.
    fn set_back<C>(mut self, world: &mut World, step: &mut Step<C>, told: &mut Told) {
        self.me.notes.slipped -= 1;
        self.me.doing = Doing::Hurt;
        if self.me.notes.slipped > 0 {
            let sinks = if self.me.notes.sinks { -1.4 } else { 0. };
            self.body.walk = Vec2::new(0., sinks);
            (self.body.velocity, self.body.gravity_scale) = (self.body.walk, 0.);
            self.me.notes.fell = 0.;
            return self.write(world);
        }
        let there = |safe: &&Safe| world.contains(safe.ground);
        let known = self.me.notes.safe.iter().rev().filter(there);
        let free = known.clone().find(|safe| !self.is_near_enemy(world, safe.at));
        let from = world.get::<Transform2>(self.who).map_or(self.at, |place| place.position);
        let to = free.or(known.clone().next()).map(|safe| safe.at).or(self.me.back).unwrap_or(from);
        let who = self.who;
        // From there it may go another way, so that place is the last one now.
        let mut safe = std::mem::take(&mut self.me.notes.safe);
        safe.sort_by_key(|safe| safe.at == to);
        self.me.notes = Notes { stood: true, wounds: self.me.notes.wounds, safe, ..Notes::default() };
        self.me.doing = Doing::Stand;
        (self.body.velocity, self.body.walk, self.body.gravity_scale) = (Vec2::ZERO, Vec2::ZERO, 1.);
        let feet = to + self.feet() - from;
        told.events.push(Event { who, what: What::Setback, at: feet, speed: 0. });
        let player = self.me.player;
        self.write(world);
        if let Some(health) = world.get_mut::<Health>(who) {
            health.safe = health.mercy.max(60);
        }
        move_to(world, step, who, to, player);
    }
}

/// Whether the collider of the ground is at this place: one box, or the tiles of a level.
fn is_ground(world: &World, ground: Entity, at: Vec2) -> bool {
    let Some(collider) = world.get::<Collider2>(ground) else { return false };
    let seen = global2(world, ground).affine_inverse() * at - collider.offset;
    let holds = |solid: &Solid, at: Vec2| match solid {
        Solid::Box { size } => at.x.abs() <= size.x * 0.5 && at.y.abs() <= size.y * 0.5,
        _ => false,
    };
    match &collider.shape {
        Solid::Compound { parts } => parts.iter().any(|part| holds(&part.shape, seen - part.offset)),
        one => holds(one, seen),
    }
}

/// Be there at once, and the camera too if it would fly over half of the level.
fn move_to<C>(world: &mut World, step: &mut Step<C>, who: Entity, to: Vec2, player: bool) {
    let from = world.get::<Transform2>(who).map_or(to, |place| place.position);
    if let Some(place) = world.get_mut::<Transform2>(who) {
        place.position = to;
    }
    step.cut(who);
    for camera in world.having::<&Camera2>().into_iter().filter(|_| player) {
        let Some(look) = world.get_mut::<Camera2>(camera) else { continue };
        if look.follow == Some(who) && (to - from).length() > f64::from(look.height) {
            look.arrived = false;
            step.cut(camera);
        }
    }
}

fn is_one_way(world: &World, ground: Entity) -> bool {
    world.get::<Collider2>(ground).is_some_and(|collider| collider.one_way)
}

/// Turn, squash and animate the pictures.
fn looks(world: &mut World, told: &Told) {
    for part in world.having::<(&Looks, &Transform2)>() {
        let own = world.has::<Platformer>(part);
        let who = if own { Some(part) } else { world.parent(part) };
        let Some((me, body)) = who.and_then(|who| Some((world.get::<Platformer>(who)?, world.get::<Character2>(who)?)))
        else {
            continue;
        };
        let events = || told.events.iter().filter(|event| Some(event.who) == who);
        // A clip is seen a tick later, and nobody lies at the flag for a tick.
        let rises = me.player && me.back_after > 0. && me.notes.down == 1;
        let (doing, side, speed) = (if rises { Doing::Stand } else { me.doing }, me.looks, body.velocity);
        let (run, landed) = (speed.x / me.speed.max(0.1), me.notes.landed > 0);
        let flips = events().any(|event| event.what == What::AirJump);
        let Some(mut look) = world.get::<Looks>(part).cloned() else { continue };
        if let Some(animation) = world.get_mut::<SpriteAnimation>(part) {
            look.play(animation, doing, speed, landed, flips);
        }
        for event in events() {
            look.swing += match event.what {
                What::Jump | What::AirJump | What::WallJump => 4.4,
                What::Spring => 9.,
                What::Land => -(event.speed * 0.22).min(5.),
                What::Dash => -4.,
                What::Splash => -2.5,
                What::Hurt => 4.,
                What::Back => 5.,
                _ => 0.,
            };
        }
        // A spring that comes to rest after one and a half swings. In the air it is a little longer, the faster it is.
        let free = matches!(doing, Doing::Jump | Doing::Fall);
        let goal = if free { (speed.y.abs() * 0.006).min(0.1) } else { 0. };
        look.swing += ((goal - look.stretch) * 620. - look.swing * 21.) * DT;
        look.stretch = (look.stretch + look.swing * DT).clamp(-0.35, 0.35);
        let tall = 1. + (look.stretch * look.soft).clamp(-0.6, 0.6);
        let runs = matches!(doing, Doing::Run | Doing::Turn | Doing::Dash);
        let lean = if runs { -run.clamp(-1.5, 1.5) * look.lean } else { 0. };
        let side = if look.left { -side } else { side };
        let has_sprite = world.get_mut::<Sprite>(part).map(|sprite| {
            sprite.flip_x = side < 0.;
            sprite.stretch = Vec2::new(1. / tall, tall);
        });
        // On the entity itself it must not turn or grow, because the collider would do so too.
        if let Some(place) = world.get_mut::<Transform2>(part).filter(|_| !own) {
            if has_sprite.is_none() {
                place.scale = Vec2::new(side / tall, tall);
            }
            place.degrees = toward(place.degrees, lean, 1.2);
        }
        world.insert(part, look);
    }
}

/// The offset of the camera takes the height of a jump away again.
fn watch(world: &mut World) {
    for camera in world.having::<(&Watch, &Camera2)>() {
        let Some(who) = world.get::<Camera2>(camera).and_then(|look| look.follow) else { continue };
        let Some((me, place)) = world.get::<Platformer>(who).zip(world.get::<Transform2>(who)) else { continue };
        let (mut y, looks) = (place.position.y, me.looks);
        let velocity = world.get::<Character2>(who).map_or(Vec2::ZERO, |body| body.velocity);
        let runs = velocity.x.abs() > me.speed * 0.4;
        let flies = matches!(me.doing, Doing::Jump | Doing::Fall | Doing::Dash | Doing::Hurt | Doing::Slide);
        if flies {
            // Where it will be when the camera follows it, after the physics.
            y += velocity.y * DT;
        }
        let Some(Watch { ahead, above, calm, side, ground }) = world.get_mut::<Watch>(camera) else { continue };
        // Below the last ground it falls along, and above a high jump it goes up: sooner for whoever a spring throws.
        let soon = (velocity.y * 0.08).clamp(0., *calm);
        let last = ground.filter(|_| flies).map_or(y, |last| last.clamp(y - *calm + soon, y));
        *ground = Some(last);
        if runs {
            *side = toward(*side, looks * *ahead, ahead.abs() * DT / 0.7);
        }
        let offset = Vec2::new(*side, *above + last - y);
        if let Some(look) = world.get_mut::<Camera2>(camera) {
            look.offset = offset;
        }
    }
}

impl Looks {
    /// The first one that its sheet has.
    fn clip(&self, wanted: &[&'static str]) -> &'static str {
        let has = |name: &&&str| self.clips.iter().any(|clip| clip == **name);
        wanted.iter().find(has).copied().unwrap_or("idle")
    }
    fn play(&self, animation: &mut SpriteAnimation, doing: Doing, speed: Vec2, landed: bool, flips: bool) {
        let pace = speed.x.abs();
        // Half way between the two paces one goes over into the other.
        let walks = pace < (self.walk + self.run) * 0.45;
        let (wanted, rate): (&[&str], f32) = match doing {
            Doing::Stand if landed => (&["land"], 1.),
            Doing::Stand => (&[], 1.),
            Doing::Run if walks => (&["walk", "run"], 1.),
            Doing::Run => (&["run", "walk"], 1.),
            Doing::Turn => (&["skid", "run", "walk"], 1.),
            Doing::Push => (&["push", "walk", "run"], 1.),
            Doing::Jump => (&["jump"], 1.),
            Doing::Fall => (&["fall", "jump"], 1.),
            Doing::Slide => (&["wall", "fall", "jump"], 1.),
            Doing::Climb => (&["climb", "wall"], if speed.length() > 0.3 { 1. } else { 0. }),
            Doing::Swim => (&["swim", "fall", "jump"], if speed.length() > 1.5 { 1.4 } else { 0.7 }),
            Doing::Dash => (&["dash", "run", "walk"], 1.),
            Doing::Hurt => (&["hurt", "fall", "jump"], 1.),
            Doing::Down => (&["die", "hurt", "fall"], 1.),
        };
        let clip = self.clip(wanted);
        // No foot slides.
        animation.speed = match clip {
            "walk" if doing == Doing::Run => (pace / self.walk).max(0.5),
            "run" if doing == Doing::Run => pace / self.run,
            _ => rate,
        };
        let flip = self.clip(&["flip", "jump"]);
        if flips {
            return animation.restart(flip);
        }
        // The turn over in the air goes on to its end.
        if flip == "flip" && animation.clip == flip && !animation.finished && matches!(doing, Doing::Jump | Doing::Fall)
        {
            return;
        }
        animation.play(clip);
    }
}

/// Dust, splashes and sounds, as most games want them. It takes what [`step`] has told. Steps, jumps and landings are
/// heard by `sounds = {}` on the entity, which knows the ground too.
pub fn show<C>(world: &mut World, step: &mut Step<C>, told: &Told) {
    for event in &told.events {
        let at = event.at;
        let effect = match event.what {
            What::Jump | What::WallJump => "jump",
            What::Land if event.speed > 6. => "land",
            What::Turn => "turn",
            What::AirJump | What::Back | What::Setback => "ring",
            What::Dash => "dash",
            What::Splash => "splash",
            What::Down => "puff",
            What::Respawn => "star",
            _ => "",
        };
        if !effect.is_empty() {
            let kind = world.get::<Platformer>(event.who).map_or("platformer", |own| own.dust.as_str());
            if !kind.is_empty() {
                step.effect(world, &format!("{kind}-{effect}"), at);
            }
        }
        let sound = match event.what {
            What::AirJump => Some(("jump", 1.25, 0.5)),
            What::WallJump => Some(("jump", 1.1, 0.5)),
            What::Dash => Some(("whoosh", 1.3, 0.6)),
            What::Spring => Some(("jump", 0.7, 0.8)),
            What::Splash => Some(("step-water", 0.8, (event.speed.abs() / 12.).clamp(0.3, 1.))),
            What::Hurt | What::Down => Some(("hurt", 1., 0.8)),
            What::Respawn => Some(("power", 1.2, 0.5)),
            _ => None,
        };
        if let Some((name, pitch, volume)) = sound {
            let sound = step.sound(name, at);
            (sound.pitch, sound.volume) = (pitch, volume);
        }
    }
}

/// Somebody who plays a level in a test, with the keys of a player: see [`Pilot`](pilot::Pilot). No game has it outside of its
/// tests.
#[cfg(test)]
pub mod pilot {
    use super::*;
    use std::fmt::Write;

    /// Plays a level to its end, so that a test proves that it can be won.
    ///
    /// Before it does something it tries that out in a copy of the game: it runs, and where that ends in spikes, in a pit,
    /// at a wall or at an enemy it goes back a little and jumps, higher, twice, with a dash, off walls or up a ladder, or
    /// waits for a moment. The first way on which nobody hurts it is the one that it takes. So a level can still change
    /// without a change of its test.
    pub struct Pilot<G: Game> {
        /// The game. After the last call it is where the pilot has come to.
        pub play: Play<G>,
        /// The keys that it holds, for a game with others: left, right, up, down, jump, dash.
        pub keys: [&'static str; 6],
        tries: Play<G>,
        won: fn(&G) -> bool,
        hand: Hand,
        /// Where it was, six times in a second.
        trace: Vec<(u64, Vec2, Doing)>,
        best: Option<Vec2>,
    }

    /// What it holds, and what it has pressed since the start.
    #[derive(Clone, Default)]
    struct Hand {
        held: [bool; 6],
        /// After how many ticks which key goes down or up.
        log: Vec<(u64, usize, bool)>,
        ticks: u64,
    }
    /// A place to come back to.
    struct Mark<G: Game> {
        moment: agentengine_game::Moment<G>,
        hand: Hand,
    }
    #[derive(Clone, Copy, Default)]
    struct Leap {
        /// First it stands, or runs, for so many ticks.
        waits: u64,
        runs: u64,
        /// Then the button is down for so many, and again after so many, and the dash comes after so many.
        hold: u64,
        again: Option<u64>,
        dash: Option<u64>,
        /// Off every wall that it touches.
        walls: bool,
        /// Up a ladder instead of all that.
        climbs: bool,
    }
    /// How it is at the moment.
    #[derive(Clone, Copy)]
    struct Now {
        at: Vec2,
        speed: Vec2,
        doing: Doing,
        ground: Option<Entity>,
        /// It can jump from here.
        stands: bool,
        wall: bool,
        lost: f32,
        brakes: f32,
        can: (bool, bool, bool),
    }
    const SECOND: u64 = 60;

    impl<G: Game> Pilot<G> {
        /// `won` says when it has come to the end: then every call is done at once.
        pub fn new(play: Play<G>, won: fn(&G) -> bool) -> Result<Self> {
            let keys = ["a", "d", "w", "s", "space", "shift"];
            let tries = play.another(1)?;
            let (hand, trace) = (Hand::default(), Vec::new());
            Ok(Self { play, keys, tries, won, hand, trace, best: None })
        }

        /// Run there, and over all that is in the way: steps, gaps, spikes, water, enemies and ladders.
        pub fn go(&mut self, x: f32) -> Result<&mut Self> {
            self.act(&format!("go to {x}"), |own, now| own.run_to(x, now.lost))
        }
        /// Jump to the ground at this place, from where it stands. It lands higher rather than lower, if both are there.
        pub fn jump_to(&mut self, x: f32) -> Result<&mut Self> {
            self.act(&format!("jump to {x}"), |own, now| {
                let start = own.mark();
                let lands =
                    |low: f32| move |own: &Self| own.now().is_some_and(|at| (at.at.x - x).abs() < 0.7 && at.at.y > low);
                let runs = [0, 6, 12, 18, 24, 32, 40];
                [now.at.y - 0.6, f32::MIN].into_iter().any(|low| {
                    runs.into_iter().any(|runs| {
                        leaps(now.can).into_iter().any(|leap| {
                            own.back(&start);
                            own.leap(Leap { runs, ..leap }, x, now.lost) && lands(low)(own)
                        })
                    })
                })
            })
        }
        /// Wait for a [`Lift`] by its name, get on it, and stay until it is at its other end.
        pub fn ride(&mut self, lift: &str) -> Result<&mut Self> {
            self.act(&format!("ride on `{lift}`"), |own, now| own.board(lift, now) && own.stay(lift, now))
        }
        /// On a ladder up or down to this height, from beside it.
        pub fn climb_to(&mut self, y: f32) -> Result<&mut Self> {
            self.act(&format!("climb to {y}"), |own, now| {
                let up = (y - now.at.y).signum();
                (0..20 * SECOND).any(|_| {
                    own.tick(0., up, false, false);
                    own.now().is_some_and(|now| (now.at.y - y).abs() < 0.12)
                })
            })
        }
        /// Dash to this side, and on until it stands.
        pub fn dash(&mut self, way: f32) -> Result<&mut Self> {
            self.act("dash", |own, now| {
                (0..3 * SECOND).any(|tick| {
                    own.tick(way.signum(), 0., false, tick < 3);
                    tick > 12 && own.now().is_some_and(|new| new.stands && new.lost <= now.lost)
                })
            })
        }
        /// Let go of all keys for so many ticks.
        pub fn wait(&mut self, ticks: u64) -> Result<&mut Self> {
            self.act("wait", |own, _| {
                (0..ticks).for_each(|_| own.tick(0., 0., false, false));
                true
            })
        }
        /// Whether the game is won, by what [`new`](Self::new) was given.
        pub fn has_won(&self) -> bool {
            (self.won)(self.play.game())
        }

        /// Where it was: the second, the place of its feet and what it did.
        pub fn trace(&self) -> String {
            let mut text = String::new();
            for (tick, at, doing) in &self.trace {
                let _ = writeln!(text, "{:.1} s  {:.1}, {:.1}  {doing:?}", *tick as f64 / 60., at.x, at.y);
            }
            text
        }
        /// All that it has pressed, for a file `tests/<name>.play`: `agentengine test` plays it then.
        /// `start` is how the game begins, such as `--scene wood --seed 1`, and `won` the path of what is true at the end.
        pub fn script(&self, start: &str, won: &str) -> String {
            let mut text = format!("start {start}\n# Written by the pilot of `move/platformer`.\n");
            let mut now = 0;
            for (tick, key, down) in &self.hand.log {
                if *tick > now {
                    let _ = writeln!(text, "step {}", tick - now);
                }
                now = *tick;
                let _ = writeln!(text, "{} {}", if *down { "hold" } else { "release" }, self.keys[*key]);
            }
            let _ = writeln!(text, "step {}\nuntil {won} --max 1", self.hand.ticks - now);
            text
        }

        // --- Trying

        /// Find a way in the copy, and then take it in the game.
        fn act(&mut self, what: &str, way: impl FnOnce(&mut Self, Now) -> bool) -> Result<&mut Self> {
            if self.has_won() {
                return Ok(self);
            }
            let before = self.hand.clone();
            self.best = None;
            self.tries.back(&self.play.copy());
            let found = self.now().is_some_and(|now| way(self, now) || self.is_won());
            if !found {
                self.hand = before;
                return Err(self.lost(what));
            }
            // Nothing stays held for the next one.
            if !self.is_won() {
                self.tick(0., 0., false, false);
            }
            let (mut next, end) = (before.log.len(), self.hand.ticks);
            for tick in before.ticks..end {
                while let Some((_, key, down)) = self.hand.log.get(next).filter(|(at, ..)| *at == tick) {
                    let key = self.keys[*key];
                    _ = if *down { self.play.hold(key) } else { self.play.release(key) };
                    next += 1;
                }
                self.play.step(1);
                if tick % 10 == 0
                    && let Some(now) = look(&self.play)
                {
                    self.trace.push((tick, now.at, now.doing));
                }
            }
            // The same keys lead to the same place, unless the game asks something else than its state.
            let places = [look(&self.play), look(&self.tries)].map(|now| now.map(|now| now.at));
            if places[0] != places[1] {
                let cause = format!("the game went another way than its copy, with the same keys, to {what}");
                return Err(Fault::new(cause).fix("`play.check()` tells what is not the same twice"));
            }
            Ok(self)
        }
        fn lost(&self, what: &str) -> Fault {
            let at = look(&self.play).map_or(Vec2::ZERO, |now| now.at);
            let best =
                self.best.map_or(String::new(), |at| format!(", and the best try ended at {:.1}, {:.1}", at.x, at.y));
            let trace = self.trace();
            let last: Vec<&str> = trace.lines().rev().take(12).collect();
            let last: Vec<&str> = last.into_iter().rev().collect();
            let seconds = self.hand.ticks as f64 / 60.;
            Fault::new(format!(
                "the pilot found no way to {what}: it is at {:.1}, {:.1} after {seconds:.1} s{best}",
                at.x, at.y
            ))
            .fix(format!(
                "go there in smaller steps, with `jump_to`, `ride` or `climb_to`, or look: `pilot.play.shot(..)`. It was at\n{}",
                last.join("\n")
            ))
        }

        fn now(&self) -> Option<Now> {
            look(&self.tries)
        }
        fn is_won(&self) -> bool {
            (self.won)(self.tries.game())
        }
        fn mark(&self) -> Mark<G> {
            Mark { moment: self.tries.copy(), hand: self.hand.clone() }
        }
        fn back(&mut self, mark: &Mark<G>) {
            self.tries.back(&mark.moment);
            self.hand.clone_from(&mark.hand);
        }
        fn tick(&mut self, x: f32, y: f32, jump: bool, dash: bool) {
            let wanted = [x < 0., x > 0., y > 0., y < 0., jump, dash];
            for (key, down) in wanted.into_iter().enumerate() {
                if self.hand.held[key] != down {
                    self.hand.held[key] = down;
                    self.hand.log.push((self.hand.ticks, key, down));
                    let key = self.keys[key];
                    _ = if down { self.tries.hold(key) } else { self.tries.release(key) };
                }
            }
            self.tries.step(1);
            self.hand.ticks += 1;
        }

        fn run_to(&mut self, x: f32, lost: f32) -> bool {
            let mut marks: Vec<Mark<G>> = Vec::new();
            let (mut near, mut since) = (f32::MAX, 0);
            let mut solved = 0;
            let mut ground = self.now();
            for tick in 0..120 * SECOND {
                let Some(now) = self.now() else { return self.is_won() };
                let far = (x - now.at.x).abs();
                if self.is_won() || far < 0.3 && now.stands && now.speed.x.abs() < 1. {
                    return true;
                }
                if now.stands && tick % 3 == 0 {
                    marks.push(self.mark());
                    if marks.len() > 24 {
                        marks.remove(0);
                    }
                }
                self.tick(now.toward(x), 0., false, false);
                let Some(new) = self.now() else { return self.is_won() };
                if (x - new.at.x).abs() < near - 0.2 {
                    (near, since) = ((x - new.at.x).abs(), 0);
                }
                since += 1;
                // Into a hole in the ground: over it, if it can, and otherwise it goes on down there.
                if let Some(from) = ground.filter(|from| new.stands && new.at.y < from.at.y - 2.4) {
                    let below = self.mark();
                    if !self.solve(x, from, lost, &mut marks, from.at.y - 1.2) {
                        self.back(&below);
                        marks.clear();
                    }
                    (near, since, ground) = (f32::MAX, 0, self.now());
                    continue;
                }
                ground = if new.stands { Some(new) } else { ground };
                let hurt = new.lost > lost || matches!(new.doing, Doing::Hurt | Doing::Down);
                if !hurt && since < 24 {
                    continue;
                }
                solved += 1;
                self.note(x, now.at);
                if self.is_won() || solved > 80 || !self.solve(x, now, lost, &mut marks, f32::MIN) {
                    return self.is_won();
                }
                (near, since, ground) = (f32::MAX, 0, self.now());
            }
            false
        }
        /// Something was in the way there: from a little before it, how does it go on? Not lower than `low`.
        fn solve(&mut self, x: f32, there: Now, lost: f32, marks: &mut Vec<Mark<G>>, low: f32) -> bool {
            let side = (x - there.at.x).signum();
            let wait = |waits| Leap { waits, ..Leap::default() };
            let all = leaps(there.can).into_iter().chain([20, 45, 80, 130].map(wait));
            for leap in all {
                // Right at the edge each step counts.
                for from in (0..marks.len()).rev().filter(|from| from % 2 == 0 || from + 9 > marks.len()) {
                    self.back(&marks[from]);
                    if !self.leap(leap, x, lost) {
                        continue;
                    }
                    let Some(now) = self.now() else { return self.is_won() };
                    let is_past = (now.at.x - there.at.x) * side > 0.4 || now.at.y > there.at.y + 0.6;
                    if (!is_past || now.at.y < low) && !self.is_won() {
                        continue;
                    }
                    // And it is not only there to be hurt.
                    let new = self.mark();
                    let is_safe = (0..10).all(|_| {
                        let Some(now) = self.now() else { return true };
                        self.tick(now.toward(x), 0., false, false);
                        now.lost <= lost && !matches!(now.doing, Doing::Hurt | Doing::Down)
                    });
                    if is_safe {
                        self.back(&new);
                        marks.truncate(from + 1);
                        return true;
                    }
                }
            }
            false
        }
        /// One leap to a place. Whether it stands somewhere afterwards, and is whole.
        fn leap(&mut self, leap: Leap, x: f32, lost: f32) -> bool {
            for tick in 0..leap.waits + leap.runs {
                let Some(now) = self.now().filter(|now| now.stands && now.lost <= lost) else { return false };
                self.tick(if tick < leap.waits { 0. } else { now.toward(x) }, 0., false, false);
            }
            if leap.climbs {
                for tick in 0..20 * SECOND {
                    self.tick(0., 1., false, false);
                    let climbs = self.now().is_some_and(|now| now.doing == Doing::Climb);
                    if tick > 4 && !climbs {
                        return tick > 12;
                    }
                }
                return false;
            }
            if leap.waits > 0 {
                // It has only waited, and goes on until it is past what was there.
                return (0..50).all(|_| {
                    let Some(now) = self.now() else { return false };
                    self.tick(now.toward(x), 0., false, false);
                    now.lost <= lost && !matches!(now.doing, Doing::Hurt | Doing::Down)
                });
            }
            let (mut wall, most) = (None, if leap.walls { 10 * SECOND } else { 3 * SECOND });
            for tick in 0..most {
                let Some(now) = self.now() else { return self.is_won() };
                if now.lost > lost || matches!(now.doing, Doing::Hurt | Doing::Down) {
                    self.note(x, now.at);
                    return false;
                }
                if self.is_won() {
                    return true;
                }
                if tick > leap.hold.min(12) && tick > 5 && now.stands {
                    self.note(x, now.at);
                    return true;
                }
                let within =
                    |from: Option<u64>, long: u64| from.is_some_and(|from| (from..from + long).contains(&tick));
                if leap.walls && now.wall && now.speed.y < 0.5 && !within(wall, 17) && tick > leap.hold {
                    wall = Some(tick + 1);
                }
                let jump = tick < leap.hold || within(leap.again, 16) || within(wall, 16);
                self.tick(now.toward(x), 0., jump, within(leap.dash, 3));
            }
            false
        }
        fn note(&mut self, x: f32, at: Vec2) {
            if self.best.is_none_or(|best| (at.x - x).abs() < (best.x - x).abs()) {
                self.best = Some(at);
            }
        }

        /// Get on a lift as soon as one of the ways leads onto it.
        fn board(&mut self, name: &str, start: Now) -> bool {
            for _ in 0..30 * SECOND / 6 {
                let Some((lift, at, _)) = self.lift(name) else { return false };
                let off = at - start.at;
                if off.x.abs() < 9. && (-4.0..5.).contains(&off.y) {
                    let mark = self.mark();
                    for hold in [0, 5, 12, 24] {
                        if self.hop_on(lift, name, hold, start) {
                            return true;
                        }
                        self.back(&mark);
                    }
                }
                (0..6).for_each(|_| self.tick(0., 0., false, false));
            }
            false
        }
        fn hop_on(&mut self, lift: Entity, name: &str, hold: u64, start: Now) -> bool {
            for tick in 0..2 * SECOND {
                let Some((now, (_, at, _))) = self.now().zip(self.lift(name)) else { return false };
                if now.lost > start.lost || now.at.y < start.at.y - 4. || matches!(now.doing, Doing::Down | Doing::Swim)
                {
                    return false;
                }
                if now.ground == Some(lift) && (now.at.x - at.x).abs() < 0.35 {
                    return true;
                }
                self.note(at.x, now.at);
                self.tick(now.toward(at.x), 0., tick < hold, false);
            }
            false
        }
        /// On it, in its middle, until it stops at its other end.
        fn stay(&mut self, name: &str, start: Now) -> bool {
            for _ in 0..60 * SECOND {
                let Some((now, (lift, at, [one, two]))) = self.now().zip(self.lift(name)) else { return false };
                let far = |stop: &Vec2| (*stop - start.at).length();
                let goal = if far(&one) > far(&two) { one } else { two };
                if (at - goal).length() < 0.03 {
                    return true;
                }
                if now.ground != Some(lift) && now.stands || now.lost > start.lost {
                    return false;
                }
                let x = if (now.at.x - at.x).abs() > 0.3 { now.toward(at.x) } else { 0. };
                self.tick(x, 0., false, false);
            }
            false
        }
        /// The lift, where it is, and its two ends.
        fn lift(&self, name: &str) -> Option<(Entity, Vec2, [Vec2; 2])> {
            let world = self.tries.game().world()?;
            let entity = world.find(name)?;
            let at = world.get::<Transform2>(entity)?.position;
            let lift = world.get::<Lift>(entity)?;
            let home = lift.home.unwrap_or(at);
            Some((entity, at, [home, home + lift.by]))
        }
    }

    impl Now {
        /// Which way to press, so that it comes to a stop there.
        fn toward(&self, x: f32) -> f32 {
            let off = x - self.at.x - self.speed.x * self.speed.x.abs() / (2. * self.brakes);
            if off.abs() < 0.12 { 0. } else { off.signum() }
        }
    }
    /// From the simple ones to the difficult ones.
    fn leaps((air, walls, dash): (bool, bool, bool)) -> Vec<Leap> {
        let one = |hold| Leap { hold, ..Leap::default() };
        let mut all = vec![one(24), one(12), one(5), Leap { climbs: true, ..one(0) }];
        if dash {
            all.extend([20, 26, 14, 32, 8].map(|dash| Leap { dash: Some(dash), ..one(24) }));
        }
        if air {
            all.extend([26, 34, 42].map(|again| Leap { again: Some(again), ..one(24) }));
        }
        if air && dash {
            all.extend([44, 54].map(|dash| Leap { again: Some(28), dash: Some(dash), ..one(24) }));
        }
        if walls {
            all.push(Leap { walls, ..one(24) });
        }
        all
    }
    fn look<G: Game>(play: &Play<G>) -> Option<Now> {
        let world = play.game().world()?;
        let (who, me) = world.all::<Platformer>().find(|(_, one)| one.player)?;
        let (body, place) = (world.get::<Character2>(who)?, world.get::<Transform2>(who)?);
        let (offset, half) = size_of(world, who);
        let stands = body.on_ground || matches!(me.doing, Doing::Swim | Doing::Climb);
        let slows = me.speed / me.stop.max(DT) * if body.on_ground { 1. } else { me.air * 0.6 };
        Some(Now {
            at: place.position + offset - Vec2::new(0., half.y),
            speed: body.velocity,
            doing: me.doing,
            ground: body.ground.filter(|_| body.on_ground),
            stands,
            wall: me.notes.wall > 0,
            lost: world.get::<Health>(who).map_or(0., |health| health.lost),
            brakes: slows.max(1.),
            can: (me.air_jumps > 0, me.walls, me.dash),
        })
    }
}
