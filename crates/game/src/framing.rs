//! Where a camera has to stand so that a picture shows somebody well: `shot --frame hero --size medium --thirds left`.
//!
//! It tries places in a fixed order, the front of the subject first, and takes the first from which all of it can be
//! seen. It counts on the processor, with the grid of `inspect`, so nothing is drawn for it. The answer is the lines of
//! a camera for a scene file, and the picture is taken through the camera that these lines give, not another one.
use crate::Mesh;
use crate::closeup::belongs;
use crate::inspect::{Clear, Solid, clear, round};
use crate::library::Library;
use crate::look::{Camera, Hidden};
use crate::places::Places;
use crate::portrait::bone;
use crate::rig::angles;
use crate::stage::{Stage, around, box_of};
use crate::view::Eye;
use agentengine_animation::{Animator, Attached, Poses};
use agentengine_core::math::real;
use agentengine_core::math::scalar::wrapf;
use agentengine_core::{Aabb, Basis, Fault, Quat, Result, Transform3D, Vec3, jobs};
use agentengine_reflect::{Reader, Reflect, StateHash, Value, json};
use agentengine_world::{Entity, Transform, World};

/// How much of its subject a picture shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum FrameSize {
    /// Head and shoulders. A thing without a head fills the picture.
    Close,
    /// From the waist up. A thing without a head takes most of the picture.
    Medium,
    /// All of it. A thing without a head has as much around it as it has itself.
    #[default]
    Full,
    /// All of it, small in its surroundings.
    Wide,
}

/// The third of the picture on which the subject stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Thirds {
    Left,
    Right,
}

/// What a [`Rig`](crate::Rig) shows of its target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(default, text = "size")]
pub struct RigFrame {
    pub size: FrameSize,
    /// Without it the target is in the middle.
    pub thirds: Option<Thirds>,
}

/// The view of a picture that shows somebody well: `{"frame": "hero", "size": "medium", "thirds": "left"}`.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Framing {
    /// The name of an entity. All that hangs on it belongs to it.
    pub frame: String,
    /// In millimetres, as that of a [`Camera`]. Without it `close` takes 85, `medium` 50, `full` 35 and `wide` 24, or a
    /// shorter one where there is no room for that.
    #[reflect(min = 1.05, max = 1375)]
    pub lens: Option<f32>,
    pub thirds: Option<Thirds>,
    pub size: FrameSize,
}

/// The lenses from which it takes one.
const LENSES: [f32; 4] = [85., 50., 35., 24.];
/// So much of the subject has to be seen, and so much of the picture may things take that are near the eye.
const SEEN: f64 = 0.97;
const NEAR: f64 = 0.1;
/// Places that are looked at together. The answer does not depend on it.
const TOGETHER: usize = 16;

/// The camera that was found.
#[derive(Clone, Debug)]
pub struct Framed {
    pub eye: Eye,
    /// For people and for programs. `text` has the lines for a scene file.
    pub told: Value,
}

/// How a subject lies in the picture.
struct Room {
    /// The part of the height that it takes.
    high: f64,
    /// So far below the middle of the picture its own is, as a part of half the height.
    low: f64,
}

fn room(size: FrameSize, has_head: bool) -> Room {
    let (high, low) = match (size, has_head) {
        // What is wanted of a person ends where the picture does.
        (FrameSize::Close | FrameSize::Medium, true) => (1., 0.),
        (FrameSize::Full, true) => (0.84, 0.),
        (FrameSize::Close, false) => (0.94, 0.),
        (FrameSize::Medium, false) => (0.72, 0.),
        (FrameSize::Full, false) => (0.5, 0.),
        (FrameSize::Wide, true) => (0.3, 0.16),
        (FrameSize::Wide, false) => (0.2, 0.1),
    };
    Room { high, low }
}

/// The air above a head, in sizes of it.
const ABOVE: f64 = 0.2;

/// So far below the middle of a head a picture of somebody ends. `hips` is the way down to them. A head can be as large
/// as the rest of a body, and `close` always shows less than `medium`.
fn below(size: FrameSize, large: f64, hips: f64) -> f64 {
    let shoulders = (hips * 0.55).clamp(large * 0.75, large * 1.5);
    if size == FrameSize::Close { shoulders } else { hips.max(shoulders * 1.3) }
}
/// So far above it the head ends, for one whose highest point is there: a hat belongs to it, and a spear does not.
fn crown(large: f64, highest: f64) -> f64 {
    highest.clamp(large * 0.5, large * 1.2)
}

/// What is wanted in the picture.
struct Subject {
    points: Vec<Vec3>,
    /// The lowest point of all of it, and how high it is.
    floor: f64,
    tall: f64,
    has_head: bool,
    /// The yaw of a camera that looks at its front.
    front: f64,
}

impl Subject {
    /// The rotation of a camera that looks at it, in degrees, as a scene file has it.
    fn rotation(&self, one: Try) -> [f64; 2] {
        [one.pitch, round(wrapf(self.front + one.turned, -180., 180.), 1)]
    }
    /// How large it looks from there: the area of the box around it.
    fn shown(&self, one: Try) -> f64 {
        let [pitch, yaw] = self.rotation(one).map(f64::to_radians);
        let turned = Quat::from_axis_angle(Vec3::UP, yaw) * Quat::from_axis_angle(Vec3::RIGHT, pitch);
        let axes = [Vec3::RIGHT, Vec3::UP].map(|axis| turned * axis);
        let [wide, high] = axes.map(|axis| {
            let along = || self.points.iter().map(|point| point.dot(axis));
            along().fold(f64::NEG_INFINITY, f64::max) - along().fold(f64::INFINITY, f64::min)
        });
        wide * high
    }
}

/// What a place is looked for in.
pub struct Around<'a> {
    pub stage: &'a Stage,
    pub world: &'a World,
    pub places: &'a Places,
    pub poses: &'a Poses,
    pub weight: f64,
    pub library: &'a Library,
}

/// One place that is tried: around the subject from its front, and down.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Try {
    lens: f32,
    turned: f64,
    pitch: f64,
    /// A lower one is tried first.
    rank: f64,
}

/// All of them, the best first. A subject on the left looks to the right, into the picture.
fn tries(framing: &Framing, subject: &Subject) -> Vec<Try> {
    let side = if framing.thirds == Some(Thirds::Right) { 1. } else { -1. };
    let turns = [25., -25., 0., 50., -50., 80., -80., 115., -115., 150., -150., 180.];
    let pitches: [f64; 5] = if subject.has_head { [-5., -16., -32., -52., 8.] } else { [-14., -30., -52., -74., 4.] };
    let usual = match framing.size {
        FrameSize::Close => 0,
        FrameSize::Medium => 1,
        FrameSize::Full => 2,
        FrameSize::Wide => 3,
    };
    let lenses = framing.lens.map_or(LENSES[usual..].to_vec(), |own| vec![own]);
    let mut around = Vec::with_capacity(turns.len() * pitches.len());
    for (i, turned) in turns.iter().enumerate() {
        for (down, pitch) in pitches.iter().enumerate() {
            let rank = i as f64 * 0.5 + down as f64 * 1.6;
            let one = Try { lens: lenses[0], turned: turned * side, pitch: *pitch, rank };
            around.push((one, if subject.has_head { 1. } else { subject.shown(one) }));
        }
    }
    // Of a coin on a table or a door that is seen from its edge there is little to see.
    let most = around.iter().map(|(_, shown)| *shown).fold(0., f64::max);
    let mut all = Vec::with_capacity(lenses.len() * around.len());
    for (shorter, lens) in lenses.into_iter().enumerate() {
        all.extend(around.iter().map(|(one, shown)| {
            let rank = one.rank + shorter as f64 * 3. + (0.5 - shown / most.max(1e-9)).max(0.) * 12.;
            Try { lens, rank, ..*one }
        }));
    }
    all.sort_by(|a, b| a.rank.total_cmp(&b.rank));
    all
}

/// Look for a place, and say what is wrong with it if there is no good one.
pub fn find(framing: &Framing, here: &Around, size: [u32; 2]) -> Result<Framed> {
    let world = here.world;
    let entity = world.find(&framing.frame).ok_or_else(|| unknown(world, &framing.frame))?;
    // What the last picture was taken of does not count.
    let place = here.places.global(world, entity, here.weight).origin;
    let (own, others): (Vec<_>, Vec<_>) = here
        .stage
        .surfaces_near(place)
        .into_iter()
        .partition(|shell| belongs(world, here.stage.items[shell.owner].entity, entity));
    if own.is_empty() {
        return Err(Fault::new(format!("`{}` shows nothing that a camera could look at", framing.frame)).fix(
            "frame an entity with a `mesh` or an `animator`, or `--view` it from a place: `--eye X,Y,Z --target X,Y,Z`",
        ));
    }
    let [own, others] = [own, others].map(|all| all.into_iter().map(Solid::new).collect::<Vec<_>>());
    let subject = subject(framing.size, entity, &own, here);
    let tried = tries(framing, &subject);
    let mut best: Option<(f64, Try, Stand, Clear)> = None;
    'search: for some in tried.chunks(TOGETHER) {
        let seen = jobs::map(some, |one| {
            let stand = stand(&subject, framing, *one, size)?;
            let clear = clear(&own, &others, &stand.eye, size, subject.floor + subject.tall * 0.12);
            Some((stand, clear))
        });
        for (one, seen) in some.iter().zip(seen) {
            let Some((stand, clear)) = seen else { continue };
            let is_good = clear.seen >= SEEN && clear.near <= NEAR;
            // The front with a leaf before it is better than the back.
            let score = clear.seen - clear.near * 0.6 - one.rank * 0.01;
            if is_good || best.as_ref().is_none_or(|(known, ..)| score > *known) {
                best = Some((score, *one, stand, clear));
            }
            if is_good {
                break 'search;
            }
        }
    }
    let Some((_, one, stand, clear)) = best else {
        return Err(Fault::new(format!("there is no place from which a camera sees `{}`", framing.frame)));
    };
    let hides = clear.by.map(|item| world.label(here.stage.items[item].entity));
    Ok(Framed { eye: stand.eye, told: tell(framing, one, &stand, &clear, hides) })
}

/// Whoever is meant by a name that nobody has.
pub fn unknown(world: &World, name: &str) -> Fault {
    let names: Vec<String> = world.entities().map(|one| world.label(one)).collect();
    Fault::new(format!("there is no entity `{name}`"))
        .fix(agentengine_reflect::closest(name, names.iter().map(String::as_str)))
}

fn subject(size: FrameSize, entity: Entity, own: &[Solid<'_>], here: &Around<'_>) -> Subject {
    let place = here.places.global(here.world, entity, here.weight);
    let hull = hull(own);
    let up = |one: &Vec3| one.y();
    let floor = hull.iter().map(up).fold(f64::INFINITY, f64::min);
    let tall = hull.iter().map(up).fold(f64::NEG_INFINITY, f64::max) - floor;
    let head = head(entity, place, own, here);
    let points = match &head {
        Some(Head { middle, down, large, crown, hips }) if matches!(size, FrameSize::Close | FrameSize::Medium) => {
            let below = below(size, *large, *hips);
            let mut points = vec![*middle - *down * (crown + ABOVE * large), *middle + *down * below];
            points.extend(ring(*middle, *down, large * 0.5));
            points.extend(ring(*middle + *down * (below * 0.6), *down, below * 0.6));
            points
        }
        _ => hull,
    };
    let ahead = place.basis * Vec3::FORWARD;
    let level = ahead.x().hypot(ahead.z()) > ahead.length() * 0.2;
    // It looks the other way.
    let front = if level { real::atan2(ahead.x(), ahead.z()).to_degrees() } else { 180. };
    Subject { points, floor, tall, has_head: head.is_some(), front }
}

/// The head of somebody as he is posed now.
struct Head {
    middle: Vec3,
    /// The way to the hips, one metre of it.
    down: Vec3,
    large: f64,
    /// How far above and below its middle it ends with what it wears, and the hips are.
    crown: f64,
    hips: f64,
}

/// `None` for whoever has no such bone.
fn head(entity: Entity, place: Transform3D, own: &[Solid<'_>], here: &Around<'_>) -> Option<Head> {
    let model = &here.world.get::<Animator>(entity)?.model;
    let around = here.library.head(model)?;
    let bone = |name: &str| bone(name, entity, here.world, here.poses, here.weight, here.library);
    let [is, rests] = bone("head")?;
    let middle = is * (rests.affine_inverse() * around.get_center());
    let hips = bone("hips").or_else(|| bone("pelvis")).map_or(middle * 0.5, |[is, _]| is.origin);
    let (middle, hips) = (place * middle, place * hips);
    let large = f64::from(around.size.y) * place.basis.get_scale().y();
    let way = hips - middle;
    let down = if way.is_zero_approx() { Vec3::DOWN } else { way.normalized() };
    let highest = jobs::map(own, |one| {
        let above = one.shell.points.iter().filter_map(|point| {
            let from = one.shell.place * *point - middle;
            let up = -from.dot(down);
            ((from + down * up).length() < large * 0.6).then_some(up)
        });
        above.fold(0., f64::max)
    });
    let crown = crown(large, highest.into_iter().fold(0., f64::max));
    (large > 0.).then(|| Head { middle, down, large, crown, hips: way.length() })
}

/// Points around a place, across a direction.
fn ring(middle: Vec3, along: Vec3, radius: f64) -> impl Iterator<Item = Vec3> {
    let aside = if along.y().abs() > 0.9 { Vec3::RIGHT } else { Vec3::UP };
    let a = along.cross(aside).normalized();
    let b = along.cross(a);
    (0..8).map(move |i| {
        let angle = f64::from(i) * std::f64::consts::FRAC_PI_4;
        middle + (a * real::cos(angle) + b * real::sin(angle)) * radius
    })
}

/// The outermost points of all surfaces in many directions. From any side they have the same outline, nearly.
fn hull(own: &[Solid<'_>]) -> Vec<Vec3> {
    const WAYS: usize = 96;
    let ways: Vec<Vec3> = (0..WAYS)
        .map(|i| {
            // Evenly over a ball.
            let up = 1. - 2. * (i as f64 + 0.5) / WAYS as f64;
            let turn = i as f64 * 2.399_963_229_728_653;
            let level = (1. - up * up).sqrt();
            Vec3::new((level * real::cos(turn)) as f32, up as f32, (level * real::sin(turn)) as f32)
        })
        .chain([Vec3::UP, Vec3::DOWN])
        .collect();
    // Of equal ones the place decides, and not the order in which the surfaces come.
    let farther = |a: (f64, Vec3), b: (f64, Vec3)| {
        let first = [a.1.x, a.1.y, a.1.z].partial_cmp(&[b.1.x, b.1.y, b.1.z]) == Some(std::cmp::Ordering::Less);
        if a.0 > b.0 || a.0 == b.0 && first { a } else { b }
    };
    let farthest = jobs::map(own, |one| {
        let place = one.shell.place;
        let back = place.basis.transposed();
        let of = |way: &Vec3| {
            let along = back * *way;
            let all = one.shell.points.iter().map(|point| (point.dot(along), *point));
            let (_, point) = all.filter(|(far, _)| far.is_finite()).reduce(farther)?;
            let point = place * point;
            Some((point.dot(*way), point))
        };
        ways.iter().map(of).collect::<Vec<_>>()
    });
    let best = |i: usize| farthest.iter().filter_map(|all| all[i]).reduce(farther);
    (0..ways.len()).filter_map(best).map(|(_, point)| point).collect()
}

/// A camera, as the lines of a scene file say it.
struct Stand {
    eye: Eye,
    camera: Value,
    transform: Value,
    /// To the middle of the subject.
    far: f64,
}

/// Where the camera stands that looks this way and has the subject in its place in the picture.
fn stand(subject: &Subject, framing: &Framing, one: Try, size: [u32; 2]) -> Option<Stand> {
    let mut camera = json!({"lens": short(one.lens.to_value().as_f64()?)});
    let mut lens = read::<Camera>(&camera)?;
    let [pitch, yaw] = subject.rotation(one);
    let turned = json!([short(pitch), short(yaw), 0]);
    let basis = Basis::from(read::<Quat>(&turned)?);
    let back = basis.transposed();
    let up = lens.half();
    let aside = up * f64::from(size[0]) / f64::from(size[1].max(1));
    let room = room(framing.size, subject.has_head);
    let third = match framing.thirds {
        None => 0.,
        Some(Thirds::Left) => -1. / 3.,
        Some(Thirds::Right) => 1. / 3.,
    };
    let points: Vec<Vec3> = subject.points.iter().map(|point| back * *point).collect();
    // Half of what it may take of the width: with some air to the edge that is nearer.
    let across = Fit::new(points.iter().map(|p| [p.x(), p.z()]), third, 0.94 - third.abs(), aside);
    let along = Fit::new(points.iter().map(|p| [p.y(), p.z()]), -room.low, room.high, up);
    let nearest = points.iter().map(|p| p.z()).fold(f64::NEG_INFINITY, f64::max);
    let farthest = points.iter().map(|p| p.z()).fold(f64::INFINITY, f64::min);
    let away = across.least().max(along.least()).max(nearest + 0.002);
    // A coin is seen from nearer than usual, and a mountain from farther away.
    if away - nearest < f64::from(lens.near) * 1.5 {
        camera["near"] = short(round((away - nearest) * 0.5, 4));
        lens = read::<Camera>(&camera)?;
    }
    if (away - farthest) * 1.2 > f64::from(lens.far) {
        camera["far"] = short(((away - farthest) * 2.).ceil());
        lens = read::<Camera>(&camera)?;
    }
    let at = basis * Vec3::new(across.at(away) as f32, along.at(away) as f32, away as f32);
    let middle = points.iter().map(|p| p.z()).sum::<f64>() / points.len() as f64;
    let digits = if away - nearest > 1. { 3 } else { 5 };
    let place = [at.x(), at.y(), at.z()].map(|n| short(round(n, digits)));
    let transform = json!({"position": place, "rotation": turned});
    let place = read::<Transform>(&transform)?.matrix();
    Some(Stand { eye: Eye { place, lens }, camera, transform, far: away - middle })
}

/// What a scene file would make of it.
fn read<T: Reflect>(value: &Value) -> Option<T> {
    T::from_value(value, &mut Reader::strict())
}
/// `35` and not `35.0`.
fn short(n: f64) -> Value {
    if n.fract() == 0. { json!(n as i64) } else { json!(n) }
}

/// One axis of the picture: points across it and towards the eye, and the part of it in which they shall lie. Both
/// edges are given as they are one metre away.
struct Fit {
    points: Vec<[f64; 2]>,
    left: f64,
    right: f64,
    /// Every edge is a line that a point must not cross: these are the points that come first.
    low: f64,
    high: f64,
}

impl Fit {
    /// `middle` and `half` are parts of half of the picture, which is `wide` one metre away.
    fn new(points: impl Iterator<Item = [f64; 2]>, middle: f64, half: f64, wide: f64) -> Self {
        let (right, left) = ((middle + half) * wide, (middle - half) * wide);
        let points: Vec<_> = points.collect();
        let low = points.iter().map(|[across, near]| across + right * near).fold(f64::NEG_INFINITY, f64::max);
        let high = points.iter().map(|[across, near]| across + left * near).fold(f64::INFINITY, f64::min);
        Self { points, left, right, low, high }
    }
    /// The least distance, from the zero of the points, from which they fit.
    fn least(&self) -> f64 {
        (self.low - self.high) / (self.right - self.left)
    }
    /// Where the eye has to be on this axis, so that at this distance there is as much air on both sides.
    fn at(&self, away: f64) -> f64 {
        let (mut from, mut to) = (self.low - self.right * away, self.high - self.left * away);
        for _ in 0..24 {
            let at = (from + to) * 0.5;
            let seen = self.points.iter().map(|[across, near]| (across - at) / (away - near));
            let [least, most] = seen.fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], n| [a.min(n), b.max(n)]);
            if least + most > self.left + self.right { from = at } else { to = at }
        }
        (from + to) * 0.5
    }
}

fn tell(framing: &Framing, one: Try, stand: &Stand, clear: &Clear, hides: Option<String>) -> Value {
    let side = if one.turned > 0. { " left" } else { " right" };
    let from = match one.turned.abs() {
        n if n < 12. => "front".to_owned(),
        n if n < 65. => format!("front{side}"),
        n if n < 100. => side.trim().to_owned(),
        n if n < 165. => format!("back{side}"),
        _ => "back".to_owned(),
    };
    let name = &framing.frame;
    let far = round(stand.far, if stand.far < 1. { 3 } else { 1 });
    let millimetres = short(one.lens.to_value().as_f64().unwrap_or_default());
    let mut text = format!("`{name}` from its {from}, {far} m away, with a lens of {millimetres} mm\n");
    let mut wrong = Vec::new();
    if clear.seen < SEEN {
        let who = hides.as_ref().map_or("something".to_owned(), |who| format!("`{who}`"));
        wrong.push(format!("{who} hides {:.0} % of it", (1. - clear.seen) * 100.));
    }
    if clear.near > NEAR {
        wrong.push(format!("things right before the camera cover {:.0} % of the picture", clear.near * 100.));
    }
    if !wrong.is_empty() {
        let fix = match (framing.lens, framing.size) {
            (Some(own), _) if own > 24. => "a shorter `--lens`, or none, needs less room",
            (_, FrameSize::Close) => "take the picture at another moment, or move what is there",
            _ => "a closer `--size` needs less room",
        };
        text += &format!("note: this is the best place around it, and {}. {fix}\n", wrong.join(", and "));
    }
    let line = |value: &Value| {
        let fields = value.as_object().into_iter().flatten().map(|(key, value)| format!("{key} = {value}"));
        format!("{{ {} }}", fields.collect::<Vec<_>>().join(", ").replace(',', ", ").replace(",  ", ", "))
    };
    text += &format!("camera = {}\ntransform = {}", line(&stand.camera), line(&stand.transform));
    let mut told = json!({
        "entity": name, "lens": millimetres, "from": from, "distance": far, "seen": round(clear.seen, 2),
        "camera": stand.camera, "transform": stand.transform, "text": text,
    });
    if clear.seen < SEEN {
        told["hidden_by"] = json!(hides);
    }
    if clear.near > NEAR {
        told["covered"] = json!(round(clear.near, 2));
    }
    told
}

/// What a [`Rig`](crate::Rig) with a `frame` shows of its target, and how it gets there.
///
/// It is measured once and kept. A wheel that turns and a sword that is swung change the box around their owner in every
/// tick, and the camera would tremble with them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Span {
    /// From the lower to the upper edge of the picture, in metres above the place of the target.
    low: f32,
    high: f32,
    /// The wish and the parts of the target for which this is right, as one number.
    of: u64,
    /// The height that it looks at now, on a soft way to the middle of the two.
    pub height: f32,
    pub height_speed: f32,
    /// So far away it stands without a wall. It gets larger only with the arm: whoever was seen from near stays there on
    /// the way.
    pub far: f32,
}

impl Span {
    /// What it is now. It counts with the target as it rests, and measures again when it has other parts or another size.
    /// `None` if the target has no size.
    pub fn new(
        known: Option<Self>,
        size: FrameSize,
        aspect: f64,
        world: &World,
        target: Entity,
        library: &Library,
    ) -> Option<Self> {
        let animator = world.get::<Animator>(target);
        let head = animator.and_then(|animator| {
            // Somebody may have come into the world only now.
            drop(library.figures_of(world));
            library.head(&animator.model)
        });
        let parts = parts(world, target, library, head.is_some());
        let mut of = StateHash::new();
        of.word(size as u64);
        for (one, own) in &parts {
            of.word(one.index() as u64);
            // What hangs on a bone is placed anew in every tick.
            let place = world.get::<Transform>(*one).filter(|_| !world.has::<Attached>(*one));
            let scale = place.map_or(Vec3::ONE, |place| place.scale);
            [own.position, own.size, scale].iter().flat_map(|v| [v.x, v.y, v.z]).for_each(|v| of.float32(v));
        }
        let of = of.finish();
        if known.is_some_and(|known| known.of == of) {
            return known;
        }
        let place = world.global(target);
        let around = |back: Transform3D| {
            parts.iter().map(|(one, own)| around(back * world.global(*one), *own)).reduce(Aabb::merge)
        };
        // What the picture shows, from its lower to its upper edge.
        let whole = |low: f64, high: f64, room: Room| {
            let shown = (high - low) / room.high;
            let middle = (low + high + shown * room.low) * 0.5;
            [middle - shown * 0.5, middle + shown * 0.5]
        };
        let [low, high] = match (head, animator) {
            (Some(head), Some(animator)) => {
                let (middle, large) = (f64::from(head.get_center().y), f64::from(head.size.y));
                let highest = around(place.affine_inverse()).map_or(0., |all| f64::from(all.end().y));
                let top = middle + crown(large, highest - middle);
                let hips = || {
                    let figures = library.figures();
                    let skeleton = &figures.rig(&animator.model)?.skeleton;
                    let hips = skeleton.find("hips").or_else(|| skeleton.find("pelvis"))?;
                    Some(skeleton.rest.place(skeleton, hips).origin.y())
                };
                let shown = match size {
                    FrameSize::Close | FrameSize::Medium => {
                        let hips = middle - hips().unwrap_or(middle * 0.5);
                        [middle - below(size, large, hips), top + large * ABOVE]
                    }
                    _ => whole(0., top, room(size, true)),
                };
                shown.map(|at| at * place.basis.get_scale().y())
            }
            _ => {
                // As it stands in the world, for what is up in the picture may be the front of the thing. Only where it
                // looks does not matter.
                let level = Quat::from_axis_angle(Vec3::UP, f64::from(angles(place.basis)[0]).to_radians());
                let level = Transform3D { basis: Basis::from(level), origin: place.origin };
                let all = around(level.affine_inverse())?;
                // Something long needs as much room as something high.
                let wide = f64::from(all.size.x.max(all.size.z)) / aspect;
                let more = (wide - f64::from(all.size.y)).max(0.) * 0.5;
                whole(f64::from(all.position.y) - more, f64::from(all.end().y) + more, room(size, false))
            }
        };
        let known = known.unwrap_or_default();
        (high > low && (high - low).is_finite()).then_some(Self { low: low as f32, high: high as f32, of, ..known })
    }

    /// How far away a rig stands with this lens, how high over the place of its target it looks, and how far it is to
    /// the side.
    pub fn arm(&self, thirds: Option<Thirds>, lens: &Camera, aspect: f64) -> [f32; 3] {
        let [low, high] = [self.low, self.high].map(f64::from);
        let half = (high - low) * 0.5;
        let distance = half / real::tan(f64::from(lens.fov).to_radians() * 0.5);
        let third = half * aspect / 3.;
        let side = match thirds {
            None => 0.,
            // The camera goes to the right, so that the target is on the left.
            Some(Thirds::Left) => third,
            Some(Thirds::Right) => -third,
        };
        [distance, (low + high) * 0.5, side].map(|v| v as f32)
    }
}

/// An entity and all that hangs on it and can be seen, each with the box around it before its place. Whoever has a head is
/// not larger for what is in his hands.
fn parts(world: &World, top: Entity, library: &Library, has_head: bool) -> Vec<(Entity, Aabb)> {
    let (mut all, mut left) = (Vec::new(), vec![top]);
    while let Some(one) = left.pop() {
        let is_held = || world.get::<Attached>(one).is_some_and(|own| !own.bone.eq_ignore_ascii_case("head"));
        if one != top && (world.has::<Hidden>(one) || has_head && is_held()) {
            continue;
        }
        left.extend(world.children(one));
        let figure = world.get::<Animator>(one).map(|own| Mesh::Model { file: own.model.clone(), part: String::new() });
        if let Some(mesh) = world.get::<Mesh>(one).cloned().or(figure) {
            all.push((one, box_of(&mesh, library)));
        }
    }
    all
}

#[cfg(test)]
mod tests;
