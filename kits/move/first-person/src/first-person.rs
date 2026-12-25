//! Somebody through whose eyes the player looks. The head sinks when it crouches and lands, tilts with steps to the
//! side, and sees more in a sprint. What it holds hangs on the camera and gives way to all of that.
use super::legs::{self, Legs, Spring, Want};
use super::moves::{self, Seen};
use agentengine_game::animation::{Attached, Track};
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use agentengine_game::{Toward, Trail};
use std::collections::BTreeMap;

// Not every game needs all of them.
#[allow(unused_imports)]
pub use super::legs::{Doing, Told, What, hurt_by_falls, knock, show};

/// Somebody who walks as the camera looks, which has a `rig` of the kind `eyes` with it as the target. Its entity has a
/// `character` too. A figure is good to have: only its shadow and its feet are noticed.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct FirstPerson {
    /// The one that the player moves.
    pub player: bool,
    /// What it wants in this tick. The step takes it, so write it in each tick for as long as it goes on.
    #[reflect(live)]
    pub wish: Wish,
    /// How it walks, runs, jumps, crouches and dodges.
    pub legs: Legs,
    /// How high its eyes are when it stands, in metres.
    #[reflect(min = 0)]
    pub eyes: f32,
    /// By how many degrees the head tilts with a run to the side. 0 is off.
    pub lean: f32,
    /// How far it sinks when it lands, in metres, for one that has jumped. 0 is off.
    #[reflect(min = 0)]
    pub dip: f32,
    /// What a sprint does to the picture: less than 1 shows more to all sides, and 1 is off.
    #[reflect(min = 0.5)]
    pub wide: f32,
    /// How fast it goes while it aims, in metres per second.
    #[reflect(min = 0)]
    pub aim_speed: f32,
    /// How much larger the picture is then.
    #[reflect(min = 0.05)]
    pub aim_zoom: f32,
    /// It aims at the moment.
    #[reflect(live)]
    pub aims: bool,
    #[reflect(memory)]
    pub head: Head,
}

impl Default for FirstPerson {
    fn default() -> Self {
        Self {
            player: false,
            wish: Wish::default(),
            legs: Legs::default(),
            eyes: 1.62,
            lean: 1.4,
            dip: 0.09,
            wide: 0.92,
            aim_speed: 2.4,
            aim_zoom: 1.45,
            aims: false,
            head: Head::default(),
        }
    }
}

/// What the head of a [`FirstPerson`] knows from the tick before: how much lower it is, how fast that changes, and the
/// same for its tilt.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Head {
    pub low: Spring,
    pub dip: Spring,
    pub tilt: Spring,
}

/// What somebody wants in one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Wish {
    /// Where to, in the world. With a length of 1 it runs, and below 0.6 it walks.
    pub way: Vec3,
    /// The button is down. The longer it is held, the higher the jump.
    pub jump: bool,
    pub sprint: bool,
    /// Walks, even if `way` is long.
    pub slow: bool,
    pub crouch: bool,
    /// A fast step out of the way: where it goes, or back if it stands.
    pub dodge: bool,
    /// One press of `crouch` or `sprint` is enough: it crouches until the next one, and sprints until it stands. So it is
    /// with a pad.
    pub stays: bool,
    /// Holds what is in its hands before its eyes, and sees it larger.
    pub aim: bool,
}

/// On something that hangs on the camera, such as a weapon, a lamp or a hand: it sways behind the eyes, goes up and down
/// with the steps, sinks in a sprint, and comes before the eye to aim.
///
/// ```toml
/// [entities.camera]
/// parts.gun = { prefab = "guns/rifle", remove = ["attached"], at = [0.3, -0.34, -0.7], held = {} }
/// ```
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Held {
    /// It comes before the eye while the player aims. A lamp stays at his side.
    pub aims: bool,
    /// Where it is then, seen from the eye: to the right, up, and negative away from it.
    pub aim: Vec3,
    /// How far it stays behind when the head turns. 0 is stiff.
    #[reflect(min = 0, max = 4)]
    pub sway: f32,
    /// How much it moves with the steps. 0 is off.
    #[reflect(min = 0, max = 4)]
    pub bob: f32,
    /// How far it turns to the side and down in a sprint, in degrees.
    pub lower: f32,
    /// Kept low, such as while the player climbs or talks.
    pub away: bool,
    /// It is really so much smaller and nearer to the eye than it was put. That looks the same, and it does not go into
    /// walls. 1 is off.
    #[reflect(min = 0.1, max = 1)]
    pub close: f32,
    #[reflect(memory)]
    pub hand: Hand,
}

impl Default for Held {
    fn default() -> Self {
        Self {
            aims: true,
            aim: Vec3::new(0., -0.2, -0.55),
            sway: 1.,
            bob: 1.,
            lower: 24.,
            away: false,
            close: 0.4,
            hand: Hand::default(),
        }
    }
}

/// The arms of the player before his own eyes, on a figure that has only arms, such as `hands/knight`. They hold a copy
/// of what he holds, and aim, shoot, load, draw, block, cast and drink as he does. In a strike they swing it.
///
/// ```toml
/// [entities.camera]
/// parts.hands = { prefab = "hands/knight", hands = {} }
/// ```
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Hands {
    /// What they do while nothing else is to be done, by the graph of the player: a state or a clip. `any` is for all
    /// others.
    pub rests: BTreeMap<String, String>,
    /// How far they move to aim, seen from the eye, so that the barrel is in the middle.
    pub aim: Vec3,
    #[reflect(memory)]
    pub copies: Vec<Copied>,
}

impl Default for Hands {
    fn default() -> Self {
        let rests = [("gunner", "aim"), ("pistol", "aim"), ("archer", "bow_hold"), ("any", "pistol_aim")];
        Self {
            rests: rests.map(|(graph, state)| (graph.to_owned(), state.to_owned())).into(),
            aim: Vec3::new(-0.13, 0.05, 0.04),
            copies: Vec::new(),
        }
    }
}

/// A thing in the hands of the player, and the one that he sees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Copied {
    pub of: Option<Entity>,
    pub seen: Option<Entity>,
}

/// What a [`Held`] thing knows from the tick before.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Hand {
    /// Where it was put in the scene. Everything else comes on top of that.
    pub rest: Option<Transform>,
    /// Where the eyes looked.
    pub looked: Option<[f32; 2]>,
    pub yaw: Spring,
    pub pitch: Spring,
    pub side: Spring,
    pub rise: Spring,
    pub aims: Spring,
    pub low: Spring,
    pub gone: Spring,
    pub back: Spring,
    pub up: Spring,
    /// A strike: degrees up, to the left and around, and metres to the front.
    #[reflect(added)]
    pub swing: [Spring; 3],
    #[reflect(added)]
    pub reach: Spring,
    /// How many double steps it has made, and how fast it goes.
    pub steps: f32,
    pub pace: Spring,
}

impl Held {
    /// The jerk of a shot: so many metres back, and so many degrees up. It comes back by itself.
    pub fn kick(&mut self, back: f32, up: f32) {
        self.hand.back.speed += back * KICK;
        self.hand.up.speed += up * KICK;
    }
}
/// The speed that takes a [`Spring`] of [`COMES_BACK`] seconds about 1 away.
const KICK: f32 = 2. * std::f32::consts::E / COMES_BACK;
const COMES_BACK: f32 = 0.09;

/// Adds the keys, except for those that the game has already: `right`, `ahead`, `jump`, `sprint`, `slow`, `crouch`,
/// `dodge` and `aim`.
pub fn keys(bindings: &mut Bindings) {
    legs::keys(bindings);
    if !bindings.actions().contains_key("aim") {
        bindings.action("aim", ["mouse right", "pad left trigger"]).label("aim", "Aim");
    }
}

impl Wish {
    /// What the keys and the pad say. `None` if that is nothing, or if nobody is the `player`.
    pub fn read(world: &World, input: &Controls) -> Option<Self> {
        world.all::<FirstPerson>().find(|(_, own)| own.player)?;
        let Want { way, jump, sprint, slow, crouch, dodge, stays, .. } = legs::read(world, input);
        let wish = Self { way, jump, sprint, slow, crouch, dodge, stays: false, aim: input.held("aim") };
        (wish != Self::default()).then_some(Self { stays, ..wish })
    }
    /// To whoever is the `player`.
    pub fn give(self, world: &mut World) {
        world.each::<&mut FirstPerson>(|_, own| {
            if own.player {
                own.wish = self;
            }
        });
    }
}

/// Once in each `step`, before `step.physics`. It tells what has happened, for [`show`] and for the rules of the game.
pub fn step<C>(world: &mut World, step: &mut Step<C>) -> Told {
    let mut told = Told::default();
    if step.is_frozen(world) {
        return told;
    }
    for who in world.having::<(&FirstPerson, &Character)>() {
        // Nobody else looks at it meanwhile.
        let Some(mut own) = world.get_mut::<FirstPerson>(who).map(std::mem::take) else { continue };
        let Wish { mut way, jump, mut sprint, slow, crouch, dodge, stays, aim } = std::mem::take(&mut own.wish);
        own.aims = aim;
        let view = View::of(world);
        if own.player {
            legs::look(world, who, Toward::Camera);
            // Nobody sprints backwards.
            let ahead = view.along(Vec2::new(0., 1.));
            sprint &= way.dot(ahead) > 0.3 * way.length();
            if own.legs.notes.sprints && !sprint && !stays {
                own.legs.notes.sprints = false;
            }
            way = way.limit_length(1.);
        }
        let most = own.aims.then_some(own.aim_speed);
        let want = Want { way, jump, sprint, slow, crouch, dodge, stays, most };
        let before = told.events.len();
        legs::go(world, step, who, &mut own.legs, &want, &mut told);
        if own.player {
            let landed = told.events[before..].iter().find(|event| event.what == What::Land).map(|event| event.speed);
            move_head(world, who, &mut own, landed, view);
            hands(world, who);
            hold(world, step, who, &own, landed);
        }
        if let Some(place) = world.get_mut::<FirstPerson>(who) {
            *place = own;
        }
    }
    told
}

/// What the eyes do.
fn move_head(world: &mut World, who: Entity, own: &mut FirstPerson, landed: Option<f32>, view: View) {
    let body = world.get::<Character>(who);
    let lowered = body.is_some_and(|body| body.crouch.is_some() || body.tall.is_some());
    let velocity = body.map_or(Vec3::ZERO, |body| body.velocity);
    let low = if lowered { (own.eyes - own.legs.low + 0.14).max(0.) } else { 0. };
    let head = &mut own.head;
    let down = head.low.go(low, 0.11);
    if let Some(speed) = landed.filter(|speed| *speed > 3.) {
        head.dip.speed += own.dip * (speed / 8.).min(2.2) * 2. * std::f32::consts::E / 0.13;
    }
    let dip = head.dip.go(0., 0.13);
    let side = velocity.dot(view.along(Vec2::new(1., 0.))) as f32 / own.legs.run.max(0.1);
    let slides = own.legs.doing == Doing::Slide;
    let tilt = if slides { -own.lean * 2.5 } else { own.lean * side.clamp(-1.5, 1.5) };
    let tilt = head.tilt.go(tilt, 0.14);
    let sprints = own.legs.doing == Doing::Sprint || slides;
    let zoom = match () {
        () if own.aims => own.aim_zoom,
        () if sprints => own.wide,
        () => 1.,
    };
    let eyes = own.eyes - down - dip;
    world.each::<&mut Rig>(|_, rig| {
        if rig.target == Some(who) && rig.kind == RigKind::Eyes {
            (rig.height, rig.lean, rig.zoom) = (Some(eyes), tilt, zoom);
        }
    });
}

/// The arms before the eyes do what those of the player do.
fn hands(world: &mut World, who: Entity) {
    let Some(figure) = moves::figure(world, who) else { return };
    let mine = |world: &World, camera| world.get::<Rig>(camera).is_some_and(|rig| rig.target == Some(who));
    for thing in world.having::<(&Hands, &Animator)>() {
        if !world.parent(thing).is_some_and(|camera| mine(world, camera)) {
            continue;
        }
        if !world.has::<Held>(thing) {
            world.insert(thing, Held::default());
        }
        let Some(mut own) = world.get::<Hands>(thing).cloned() else { continue };
        copy(world, figure, thing, &mut own);
        let Some(body) = world.get::<Animator>(figure) else { continue };
        let rest = own.rests.get(&body.graph).or_else(|| own.rests.get("any")).cloned().unwrap_or_default();
        let (graph, paused, deed) = (body.graph.clone(), body.paused, deed(body));
        if let Some(seen) = world.get_mut::<Animator>(thing) {
            if seen.graph != graph {
                seen.graph = graph;
                seen.layers.clear();
            }
            seen.paused = paused;
            if let Some(track) = deed {
                seen.layers.insert("arms".into(), track);
            } else {
                seen.play_on("arms", &rest, 0.2);
            }
        }
        world.insert(thing, own);
    }
}

/// What somebody does with the arms, unless it is only a part of walking, falling or a strike.
fn deed(body: &Animator) -> Option<Track> {
    let is_deed = |state: &str| !state.is_empty() && !state.starts_with("hurt");
    if let Some(track) = body.layers.get("arms").filter(|track| is_deed(&track.state)) {
        return Some(track.clone());
    }
    let now = body.current().filter(|_| !body.down)?;
    let is_own = ["cast", "summon", "throw", "drink", "interact", "open", "pick_up", "block", "parry", "wave", "bash"]
        .iter()
        .any(|name| now.state.starts_with(name));
    is_own.then(|| Track { state: now.state.clone(), playing: vec![now.clone()] })
}

/// Make what the player holds once more for the arms that he sees, as soon as it is something else.
fn copy(world: &mut World, figure: Entity, arms: Entity, own: &mut Hands) {
    let in_hand = |world: &World, thing: &Entity| {
        world.get::<Attached>(*thing).is_some_and(|on| on.bone.starts_with("hand") || on.bone.starts_with("lowerarm"))
    };
    let mut held: Vec<Entity> = world.children(figure).iter().copied().filter(|thing| in_hand(world, thing)).collect();
    let mut i = 0;
    while let Some(thing) = held.get(i).copied() {
        held.extend(world.children(thing));
        i += 1;
    }
    let is_same = held.len() == own.copies.len()
        && held
            .iter()
            .zip(&own.copies)
            .all(|(thing, old)| old.of == Some(*thing) && old.seen.is_some_and(|seen| world.contains(seen)));
    if !is_same {
        for old in std::mem::take(&mut own.copies).into_iter().filter_map(|old| old.seen) {
            world.despawn(old);
        }
        for thing in &held {
            let seen = world.spawn_unnamed();
            let above = world.parent(*thing);
            let parent = own.copies.iter().find(|old| old.of == above).and_then(|old| old.seen);
            let _ = world.attach(seen, Some(parent.unwrap_or(arms)));
            for name in ["transform", "mesh", "material", "look", "attached", "spans", "light", "trail"] {
                if let Some(part) = world.copy_component(*thing, name) {
                    world.put(seen, &part);
                }
            }
            own.copies.push(Copied { of: Some(*thing), seen: Some(seen) });
        }
    }
    for Copied { of, seen } in own.copies.iter().copied() {
        let Some((of, seen)) = of.zip(seen) else { continue };
        if !world.has::<Hidden>(of) {
            world.remove::<Hidden>(seen);
        } else if !world.has::<Hidden>(seen) {
            world.insert(seen, Hidden);
        }
        if world.get::<Seen>(of).is_none_or(|known| known.copy != Some(seen)) {
            world.insert(of, Seen { copy: Some(seen), jerk: 0. });
        }
    }
}

/// Where the hands are in a strike, in degrees up, to the left and around, how far they reach to the front, and whether
/// it can hit now.
fn stroke<C>(world: &mut World, step: &Step<C>, who: Entity) -> Option<([f32; 3], f32, bool)> {
    let figure = moves::figure(world, who)?;
    let now = world.get::<Animator>(figure)?.current()?;
    let (name, time) = (now.state.clone(), now.time);
    let [from, to] = *moves::find(world, step, who, &name)?.windows.get("hit")?;
    let (begin, end, far): ([f32; 3], [f32; 3], f32) = if name.contains("thrust") || name.contains("bash") {
        ([6., -10., 0.], [-14., 8., 0.], 0.34)
    } else if name.contains("heavy") || name.contains("chop") || name.ends_with("_3") {
        ([30., -8., -18.], [-46., 10., 4.], 0.16)
    } else if name.ends_with("_2") {
        ([-6., 30., 44.], [-22., -26., -42.], 0.12)
    } else {
        ([6., -24., -40.], [-30., 34., 62.], 0.12)
    };
    let ease = |t: f64| (t.clamp(0., 1.) * t.clamp(0., 1.) * (3. - 2. * t.clamp(0., 1.))) as f32;
    let (strikes, back) = (ease((time - from) / (to - from).max(0.01)), ease((time - to) / 0.3));
    let raised = ease(time / from.max(0.01));
    let at = [0, 1, 2].map(|i| (begin[i] * raised + (end[i] - begin[i]) * strikes) * (1. - back));
    Some((at, far * strikes * (1. - back), (from..to + 0.03).contains(&time)))
}

const LEANS: [f32; 3] = [-7., -3., 12.];
/// The right shoulder, around which arms turn, seen from the eye.
const SHOULDER: Vec3 = Vec3::new(0.16, -0.36, -0.05);

/// What is in the hands.
fn hold<C>(world: &mut World, step: &Step<C>, who: Entity, own: &FirstPerson, landed: Option<f32>) {
    let body = world.get::<Character>(who);
    let (velocity, stands) = body.map_or((Vec3::ZERO, true), |body| (body.velocity, body.on_ground));
    let fast = (velocity.x * velocity.x + velocity.z * velocity.z).sqrt();
    let (swing, reach, cuts) = stroke(world, step, who).unwrap_or_default();
    for thing in world.having::<(&Held, &Transform)>() {
        let camera = world.parent(thing);
        let Some(rig) = camera.and_then(|camera| world.get::<Rig>(camera)) else { continue };
        if rig.target != Some(who) {
            continue;
        }
        let looks = [rig.yaw.unwrap_or(0.), rig.pitch.unwrap_or(0.)];
        let bobs = rig.bob > 0.;
        let right = View { yaw: looks[0], ..View::default() }.along(Vec2::new(1., 0.));
        let (Some(mut held), Some(mut place)) =
            (world.get::<Held>(thing).cloned(), world.get::<Transform>(thing).copied())
        else {
            continue;
        };
        // Shots of what is in the hands, or of this itself.
        let hands = world.get::<Hands>(thing).cloned();
        let shoots: Vec<Entity> = match &hands {
            Some(hands) => hands.copies.iter().filter_map(|copied| copied.of).collect(),
            None => vec![thing],
        };
        if hands.is_none() && !world.has::<Seen>(thing) {
            world.insert(thing, Seen::default());
        }
        for one in shoots {
            let up = world.get_mut::<Seen>(one).map_or(0., |seen| std::mem::take(&mut seen.jerk));
            if up > 0. {
                held.kick(0.022 + 0.012 * up, 1.2 + 2. * up);
            }
        }
        // The hands swing the blade, and it does not move in them.
        for seen in hands.iter().flat_map(|hands| &hands.copies).filter_map(|copied| copied.seen) {
            if let Some(trail) = world.get_mut::<Trail>(seen) {
                (trail.on, trail.speed) = (cuts, 0.);
            }
        }
        // A blade or a staff is not held as straight as a barrel.
        let rests = |own: &Hands| {
            let does = world.get::<Animator>(thing).and_then(|seen| seen.layers.get("arms")).map(|track| &track.state);
            does == own.rests.get("any")
        };
        let leans = if hands.as_ref().is_some_and(rests) { LEANS } else { [0.; 3] };
        let Held { aims, aim, sway, bob, lower, away, close, .. } = held;
        let hand = &mut held.hand;
        let rest = *hand.rest.get_or_insert(place);
        let [yaw, pitch] = hand.looked.replace(looks).unwrap_or(looks);
        let turned = |now: f32, before: f32| ((now - before + 180.).rem_euclid(360.) - 180.).clamp(-12., 12.);
        // It stays behind a little and comes after.
        let yaw = hand.yaw.go(-turned(looks[0], yaw) * 1.1 * sway, 0.13).clamp(-9., 9.);
        let pitch = hand.pitch.go(-turned(looks[1], pitch) * 0.9 * sway, 0.13).clamp(-7., 7.);
        let side = hand.side.go(velocity.dot(right) as f32 * 0.006 * sway, 0.15);
        if let Some(speed) = landed.filter(|speed| *speed > 3.) {
            hand.rise.speed -= (speed * 0.055).min(0.9) * sway;
        }
        let rise = if stands { 0. } else { (-velocity.y * 0.006).clamp(-0.04, 0.06) };
        let rise = hand.rise.go(rise * sway, 0.12);
        let aims = hand.aims.go(if own.aims && aims { 1. } else { 0. }, 0.09).clamp(0., 1.);
        let sprints = own.legs.doing == Doing::Sprint && !own.aims;
        let low = hand.low.go(if sprints { 1. } else { 0. }, 0.14);
        let gone = hand.gone.go(if away { 1. } else { 0. }, 0.16);
        let (back, up) = (hand.back.go(0., COMES_BACK), hand.up.go(0., COMES_BACK));
        let pace = hand.pace.go(if stands { fast } else { 0. }, 0.15).max(0.);
        hand.steps = (hand.steps + pace / (1.1 + 0.24 * pace) * Tick::DT as f32) % 1.;
        let turn = std::f64::consts::TAU * f64::from(hand.steps);
        let far = if bobs { (pace / 5.).min(1.4) * bob * (1. - 0.85 * aims) * 0.014 } else { 0. };
        let (across, down) = (real::sin(turn) as f32 * far, real::cos(turn * 2.) as f32 * far * 0.7);
        let calm = 1. - 0.75 * aims;
        let aim = hands.as_ref().map_or(aim, |hands| rest.position + hands.aim);
        let at = rest.position.lerp(aim, aims.into());
        let shift = Vec3::new(
            across - side * calm - low * 0.05,
            down + rise * calm - low * 0.05 - gone * 0.6,
            back + low * 0.04,
        );
        let mut angles = Vec3::new(
            pitch * calm + up - low * lower * 0.45 - gone * 40.,
            yaw * calm + low * lower,
            -side * 60. * calm + across * 90. + low * 6.,
        );
        // A thing turns around itself, and arms around the shoulder.
        let mut pivot = at;
        if hands.is_some() {
            pivot = SHOULDER;
            let [x, y, z] = [0, 1, 2].map(|i| hand.swing[i].go(swing[i] + leans[i], 0.022));
            angles += Vec3::new(x, y, z);
            pivot.z -= hand.reach.go(reach, 0.022);
        }
        let turn = Quat::from_euler(Vec3::new(angles.x.to_radians(), angles.y.to_radians(), angles.z.to_radians()));
        let from = if hands.is_some() { SHOULDER } else { at };
        place.position = (pivot + turn * (at - from) + shift) * f64::from(close);
        place.scale = rest.scale * f64::from(close);
        place.rotation = turn * rest.rotation;
        world.insert(thing, held);
        world.insert(thing, place);
    }
}

pub fn types(types: &mut Types) {
    types.add::<FirstPerson>().add::<Held>().add::<Hands>();
}
