//! From where a scene is seen: the camera of the game, a side of the scene, or any other place.
use crate::Controls;
use crate::alone::Alone;
use crate::framing::{Framing, unknown};
use crate::look::Camera;
use crate::rig;
use agentengine_core::math::scalar::single::wrapf;
use agentengine_core::{Aabb, Basis, Fault, Quat, Result, Transform3D, Vec2, Vec3};
use agentengine_reflect::{Reader, Reflect, Value, closest};
use agentengine_render::{Pose, Projection};
use agentengine_world::World;

/// A camera at its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    /// It looks along -Z.
    pub place: Transform3D,
    pub lens: Camera,
}

impl Eye {
    pub fn looking(from: Vec3, at: Vec3, lens: Camera) -> Self {
        let up = if (at - from).normalized().y.abs() > 0.999 { Vec3::FORWARD } else { Vec3::UP };
        let place = Transform3D { basis: Basis::IDENTITY, origin: from };
        Self { place: if (at - from).is_zero_approx() { place } else { place.looking_at(at, up) }, lens }
    }

    pub(crate) fn along(from: Vec3, view: &View, lens: Camera) -> Self {
        Self { place: Transform3D { basis: Basis::from(view.rotation()), origin: from }, lens }
    }

    pub(crate) fn projection(&self) -> Projection {
        match self.lens.ortho {
            Some(height) => Projection::Orthographic { height: f64::from(height) },
            None => Projection::Perspective { fov_y: f64::from(self.lens.fov) },
        }
    }

    /// In front of the eye, with -Z as the distance along the view.
    pub(crate) fn local(&self, point: Vec3) -> Vec3 {
        self.place.orthonormalized().inverse() * point
    }
    /// Half of the height that is seen at this distance.
    fn half(&self, distance: f64) -> f64 {
        match self.lens.ortho {
            Some(height) => f64::from(height) * 0.5,
            None => distance * self.lens.half(),
        }
    }
    /// From the space of the eye to a picture of this size, from its upper left corner.
    pub(crate) fn flatten(&self, local: Vec3, size: Vec2) -> Option<Vec2> {
        let distance = -local.z();
        if distance < f64::from(self.lens.near) {
            return None;
        }
        let scale = size.y() * 0.5 / self.half(distance);
        Some(Vec2::new((size.x() * 0.5 + local.x() * scale) as f32, (size.y() * 0.5 - local.y() * scale) as f32))
    }
    /// Where a point of the scene is in a picture. `None` behind the eye.
    pub fn project(&self, point: Vec3, size: Vec2) -> Option<Vec2> {
        self.flatten(self.local(point), size)
    }
    /// A line of the scene in a picture, cut off where it goes behind the eye.
    pub(crate) fn project_line(&self, from: Vec3, to: Vec3, size: Vec2) -> Option<(Vec2, Vec2)> {
        let (mut a, mut b) = (self.local(from), self.local(to));
        let near = -f64::from(self.lens.near) * 1.01;
        if a.z() > near && b.z() > near {
            return None;
        }
        if a.z() > near {
            a = a.lerp(b, (near - a.z()) / (b.z() - a.z()));
        } else if b.z() > near {
            b = b.lerp(a, (near - b.z()) / (a.z() - b.z()));
        }
        Some((self.flatten(a, size)?, self.flatten(b, size)?))
    }
    /// From the eye through a point of the picture.
    pub fn ray(&self, at: Vec2, size: Vec2) -> (Vec3, Vec3) {
        let (x, y) = (at.x() - size.x() * 0.5, size.y() * 0.5 - at.y());
        let place = self.place.orthonormalized();
        let half = self.half(1.) / (size.y() * 0.5);
        match self.lens.ortho {
            Some(_) => {
                let from = place * Vec3::new((x * half) as f32, (y * half) as f32, 0.);
                (from, place.basis * Vec3::FORWARD)
            }
            None => {
                let direction = Vec3::new((x * half) as f32, (y * half) as f32, -1.).normalized();
                (place.origin, place.basis * direction)
            }
        }
    }

    /// The direction in which it looks, through the middle of the picture.
    pub fn ahead(&self) -> Vec3 {
        self.place.orthonormalized().basis * Vec3::FORWARD
    }
    /// Where a point of the picture lies on level ground of this height. `None` if that is behind the eye, or the sky.
    pub fn ground(&self, at: Vec2, size: Vec2, height: f64) -> Option<Vec3> {
        let (from, way) = self.ray(at, size);
        let along = (height - from.y()) / way.y();
        (along.is_finite() && along >= 0.).then(|| from + way * along)
    }
    /// From where the last tick shows the scene: the [`Camera`] with the highest priority. A [`Rig`](crate::Rig) does
    /// not shake here, so this is what a shot in `step` begins with:
    /// `physics.ray(eye.place.origin, eye.ahead(), 100., &Filter::all().without(player))`.
    pub fn of(world: &World) -> Option<Self> {
        rig::eye(world).or_else(|| {
            let (entity, lens) = rig::front(world)?;
            Some(Self { place: world.global(entity), lens: *lens })
        })
    }

    pub(crate) fn pose(&self) -> Pose {
        self.place.orthonormalized().into()
    }
}

/// Which way the player looks, for a game that is seen through the eyes of somebody or from behind them.
///
/// A [`Rig`](crate::Rig) in the scene does all of this by itself: `View::of(&self.world)` is its view, to walk along it.
/// What follows is for a game that moves its camera with its own code.
///
/// It is a part of the state. Give it to [`Game::view`](crate::Game::view), and [`Frame::view`](crate::Frame::view)
/// looks where it does at the moment of the picture, with all that the mouse has done until then. A view that turns
/// only with the ticks trembles, and follows the hand too late.
///
/// ```
/// use agentengine_game::View;
/// use agentengine_game::prelude::*;
///
/// #[derive(Clone, Reflect)]
/// struct Walk {
///     world: World,
///     view: View,
/// }
/// #[derive(Clone, Reflect)]
/// enum Command {
///     Look { yaw: f32, pitch: f32 },
/// }
/// impl Game for Walk {
///     const NAME: &str = "walk";
///     type Command = Command;
///     fn new(start: &mut Start) -> Result<Self> {
///         let mut world = start.world();
///         world.spawn("player");
///         // `arm: 3.5, side: 0.6` looks over the shoulder.
///         Ok(Self { world, view: View::default() })
///     }
///     fn mouse(&self) -> Mouse {
///         Mouse::Captured // Only then the mouse turns the view.
///     }
///     fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
///         if let Some([yaw, pitch]) = self.view.turned(input) {
///             send.push(Command::Look { yaw, pitch });
///         }
///     }
///     fn step(&mut self, step: &mut Step<Command>) {
///         for Command::Look { yaw, pitch } in step.commands {
///             self.view.turn(*yaw, *pitch);
///         }
///         // Whoever walks goes along `self.view.along(walk)`.
///     }
///     fn view(&self) -> Option<View> {
///         Some(self.view)
///     }
///     fn draw(&self, frame: &mut Frame) {
///         let Some(player) = self.world.find("player") else { return };
///         let head = frame.place(player).origin + Vec3::UP * 1.7;
///         frame.look_along(frame.view.eye(head), frame.view, 70.);
///     }
/// }
/// # let mut play = Play::<Walk>::new(1).unwrap();
/// # play.send(Command::Look { yaw: 90., pitch: 200. }).step(1);
/// # assert_eq!((play.game().view.yaw, play.game().view.pitch), (90., 85.));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct View {
    /// In degrees, to the left. Zero looks along -Z.
    pub yaw: f32,
    /// In degrees, up.
    pub pitch: f32,
    /// How far the eye is behind the player. Zero is the first person.
    pub arm: f32,
    /// How far it is to the right of that.
    pub side: f32,
    /// Degrees for one point of the mouse.
    pub speed: f32,
    /// The pitch stays between these.
    pub limits: [f32; 2],
}

impl Default for View {
    fn default() -> Self {
        Self { yaw: 0., pitch: 0., arm: 0., side: 0., speed: 0.07, limits: [-85., 85.] }
    }
}

impl View {
    /// That of the [`Rig`](crate::Rig) that is seen, so that `View::of(&self.world).along(walk)` goes where the player
    /// looks. Without one it looks along -Z.
    pub fn of(world: &World) -> Self {
        rig::view(Some(world)).unwrap_or_default()
    }
    /// How far the mouse has turned it since the last tick, as yaw and pitch for a command.
    pub fn turned(&self, input: &Controls) -> Option<[f32; 2]> {
        let motion = input.motion() * f64::from(-self.speed);
        (motion != Vec2::ZERO).then_some([motion.x, motion.y])
    }
    /// So many degrees to the left and up, within the limits.
    pub fn turn(&mut self, yaw: f32, pitch: f32) {
        self.yaw = wrapf(self.yaw + yaw, -180., 180.);
        self.pitch = (self.pitch + pitch).clamp(self.limits[0], self.limits[1].max(self.limits[0]));
    }

    pub fn rotation(&self) -> Quat {
        self.level() * Quat::from_axis_angle(Vec3::RIGHT, f64::from(self.pitch).to_radians())
    }
    fn level(&self) -> Quat {
        Quat::from_axis_angle(Vec3::UP, f64::from(self.yaw).to_radians())
    }
    /// The direction in which it looks.
    pub fn ahead(&self) -> Vec3 {
        self.rotation() * Vec3::FORWARD
    }
    /// The direction on the ground for a wish such as `input.vector("right", "ahead")`.
    pub fn along(&self, wish: Vec2) -> Vec3 {
        self.level() * Vec3::new(wish.x, 0., -wish.y)
    }
    /// Where the eye is, for a player whose head is here.
    pub fn eye(&self, head: Vec3) -> Vec3 {
        head + self.rotation() * Vec3::new(self.side, 0., self.arm)
    }

    /// Between two ticks, the short way around.
    pub(crate) fn between(before: &Self, now: &Self, weight: f64) -> Self {
        if weight >= 1. {
            return *now;
        }
        let part = weight as f32;
        let mix = |a: f32, b: f32| a + (b - a) * part;
        let yaw = before.yaw + wrapf(now.yaw - before.yaw, -180., 180.) * part;
        let (pitch, arm, side) = (mix(before.pitch, now.pitch), mix(before.arm, now.arm), mix(before.side, now.side));
        Self { yaw, pitch, arm, side, ..*now }
    }
    /// With what the mouse has done and no tick has seen.
    pub(crate) fn followed(mut self, motion: Vec2) -> Self {
        if motion != Vec2::ZERO {
            let motion = motion * f64::from(-self.speed);
            self.turn(motion.x, motion.y);
        }
        self
    }
}

/// What to look at in a picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Sight {
    /// As the player sees it.
    #[default]
    Game,
    /// The whole scene from this direction. The name is one of [`SIDES`].
    Side(Vec3),
    /// Everything: the scene from `iso`, or the whole flat world.
    All,
    /// Near an entity and what belongs to it, or through it if it has a camera.
    Entity(String),
    Free {
        eye: Vec3,
        target: Vec3,
        fov: f32,
    },
    /// A flat world around this place.
    Flat {
        center: Vec2,
        height: f32,
    },
    /// From above around an entity, and what is higher than a person is cut off: rooms with a ceiling, houses with a roof.
    Plan(String),
    /// All of it or an entity from a side and a little from above, so many degrees to the right of the front.
    Orbit {
        around: Option<String>,
        degrees: f32,
    },
    /// An effect, a prefab or a model without the game around it.
    Alone(Alone),
    /// From a place that shows somebody well, see [`Framing`].
    Framed(Framing),
    /// From exactly here.
    Through(Eye),
}

/// The names of the views, with the direction to the eye.
pub const SIDES: [(&str, Vec3); 7] = [
    ("iso", Vec3::new(0.75, 0.62, 1.)),
    ("front", Vec3::new(0., 0., 1.)),
    ("back", Vec3::new(0., 0., -1.)),
    ("left", Vec3::new(-1., 0., 0.)),
    ("right", Vec3::new(1., 0., 0.)),
    ("top", Vec3::new(0., 1., 0.)),
    ("bottom", Vec3::new(0., -1., 0.)),
];

/// A view of a sheet can lie some ticks ahead: `+30`, or `top+30`.
pub fn moment(name: &str) -> (&str, Option<u64>) {
    match name.rsplit_once('+') {
        Some((view, ticks)) if !ticks.is_empty() && ticks.bytes().all(|b| b.is_ascii_digit()) => {
            (view, ticks.parse().ok())
        }
        _ => (name, None),
    }
}

/// Four views from all sides for `orbit` and `orbit:hero`, and any other view as it is. In `orbit+30` all of them lie 30
/// ticks ahead.
pub fn orbits(name: &str) -> Vec<String> {
    let (view, _) = moment(name);
    if view != ORBIT && (!view.starts_with("orbit:") || view.contains('@')) {
        return vec![name.to_owned()];
    }
    [0, 90, 180, 270].map(|degrees| format!("{view}@{degrees}{}", &name[view.len()..])).into()
}
/// `orbit` and `orbit@90` around this entity. Any other view as it is.
pub fn circling(name: &str, around: Option<&str>) -> String {
    let (view, _) = moment(name);
    match (view.strip_prefix(ORBIT), around) {
        (Some(rest), Some(who)) if rest.is_empty() || rest.starts_with('@') => {
            format!("{ORBIT}:{who}{}", &name[ORBIT.len()..])
        }
        _ => name.to_owned(),
    }
}
const ORBIT: &str = "orbit";

/// The direction to the eye for [`Sight::Orbit`].
pub fn turned(degrees: f32) -> Vec3 {
    let angle = f64::from(degrees).to_radians();
    Vec3::new(angle.sin() as f32, 0.4, angle.cos() as f32)
}

impl Sight {
    /// Nothing is the view of the player.
    pub(crate) fn parse_optional(value: &Value, world: Option<&World>) -> Result<Self> {
        if value.is_null() { Ok(Self::Game) } else { Self::parse(value, world) }
    }

    /// A name, or an object: `{"eye": [0, 3, 8], "target": [0, 1, 0], "fov": 40}`, `{"entity": "player"}`,
    /// or both to look at an entity from a place. In a flat world `{"center": [3, 2], "height": 8}`. And [`Framing`]
    /// finds a place: `{"frame": "player", "size": "close"}`.
    pub fn parse(value: &Value, world: Option<&World>) -> Result<Self> {
        let entity = |name: &str| {
            let world = world.ok_or_else(|| Fault::new("this game has no entities to look at"))?;
            world.find(name).ok_or_else(|| {
                let names: Vec<String> = world.entities().map(|e| world.label(e)).collect();
                let known = names.iter().map(String::as_str);
                Fault::new(format!("there is no view and no entity `{name}`"))
                    .fix(closest(name, known.chain(SIDES.iter().map(|(name, _)| *name)).chain(["game", "all"])))
            })
        };
        if let Some(name) = value.as_str() {
            // A place written in a shell.
            if name.starts_with('{') {
                let value = agentengine_reflect::serde_json::from_str(name)
                    .map_err(|e| Fault::new(format!("the view is not JSON: {e}")))?;
                return Self::parse(&value, world);
            }
            if let Some(alone) = Alone::parse(name) {
                return Ok(Self::Alone(alone));
            }
            if name == "plan" || name.starts_with("plan:") {
                let followed = |world: &World| {
                    let (camera, _) = rig::front(world)?;
                    Some(world.label(world.get::<crate::Rig>(camera)?.target?))
                };
                let who = name.strip_prefix("plan:").map(str::to_owned).or_else(|| followed(world?));
                let who = who.unwrap_or_else(|| "player".into());
                return entity(&who).map(|_| Self::Plan(who)).map_err(|fault| {
                    if name == "plan" {
                        Fault::new("the plan needs somebody in its middle").fix("such as `plan:door`")
                    } else {
                        fault
                    }
                });
            }
            if let Some(rest) = name.strip_prefix(ORBIT).filter(|rest| rest.is_empty() || rest.starts_with([':', '@']))
            {
                let (who, degrees) = rest.rsplit_once('@').unwrap_or((rest, "0"));
                let degrees = degrees.parse().ok().filter(|degrees: &f32| degrees.is_finite()).ok_or_else(|| {
                    Fault::new(format!("`{degrees}` in the view `{name}` is no number of degrees"))
                        .fix("such as `orbit@90`")
                })?;
                let around = who.strip_prefix(':').map(|who| entity(who).map(|_| who.to_owned())).transpose()?;
                return Ok(Self::Orbit { around, degrees });
            }
            return match SIDES.iter().find(|(own, _)| *own == name) {
                _ if name.is_empty() || name == "game" => Ok(Self::Game),
                _ if name == "all" => Ok(Self::All),
                Some((_, direction)) => Ok(Self::Side(*direction)),
                None => entity(name).map(|_| Self::Entity(name.into())),
            };
        }
        let odd = |what: &str| {
            Fault::new(format!("{what} in the view {value}"))
                .fix(r#"use a name, {"entity": "player"}, or {"eye": [0, 3, 8], "target": [0, 1, 0], "fov": 50}"#)
        };
        let object = value.as_object().ok_or_else(|| odd("there is no name or object"))?;
        if object.contains_key("frame") {
            let mut reader = Reader::strict();
            let framing = Framing::from_value(value, &mut reader);
            reader.finish()?;
            let framing = framing.ok_or_else(|| odd("there is no name"))?;
            let world = world.ok_or_else(|| Fault::new("this game has no entities to look at"))?;
            return match world.find(&framing.frame) {
                Some(_) => Ok(Self::Framed(framing)),
                None => Err(unknown(world, &framing.frame)),
            };
        }
        if let Some(flat) = crate::plane::parse(object) {
            return flat.map(|(center, height)| Self::Flat { center, height });
        }
        if let Some(key) = object.keys().find(|key| !["eye", "target", "fov", "entity"].contains(&key.as_str())) {
            return Err(odd(&format!("`{key}` is not known")));
        }
        let point = |key: &str| {
            let Some(list) = object.get(key) else { return Ok(None) };
            let numbers: Option<Vec<f32>> =
                list.as_array().and_then(|list| list.iter().map(|n| n.as_f64().map(|n| n as f32)).collect());
            match numbers.as_deref() {
                Some([x, y, z]) => Ok(Some(Vec3::new(*x, *y, *z))),
                _ => Err(odd(&format!("`{key}` is no list of three numbers"))),
            }
        };
        let fov = object.get("fov").map_or(Ok(50.), |v| {
            v.as_f64().filter(|v| (1.0..170.).contains(v)).ok_or_else(|| odd("`fov` is no number from 1 to 170"))
        })? as f32;
        let named = object.get("entity").map(|v| v.as_str().ok_or_else(|| odd("`entity` is no name"))).transpose()?;
        match (point("eye")?, point("target")?, named) {
            (None, None, Some(name)) => entity(name).map(|_| Self::Entity(name.into())),
            (Some(eye), None, Some(name)) => {
                let target = world.map_or(Vec3::ZERO, |w| w.find(name).map_or(Vec3::ZERO, |e| w.global(e).origin));
                entity(name).map(|_| Self::Free { eye, target, fov })
            }
            (Some(eye), Some(target), None) => Ok(Self::Free { eye, target, fov }),
            (Some(eye), None, None) => Ok(Self::Free { eye, target: Vec3::ZERO, fov }),
            _ => Err(odd("an `eye` is missing")),
        }
    }
}

/// The plan around a place: from high above, and nearer than the plane at 2.3 m over it nothing is drawn. The walls still
/// show their sides, as those in the picture of a doll's house do.
pub fn plan(at: Vec3) -> Eye {
    const HIGH: f64 = 26.;
    let lens = Camera { near: HIGH as f32 - 2.3, far: HIGH as f32 + 60., ..Camera::fov(46.) };
    Eye::looking(at + Vec3::UP * HIGH, at, lens)
}

/// See all of `bounds` from a direction, in a picture of this shape.
pub fn fit(bounds: Aabb, direction: Vec3, aspect: f64) -> Eye {
    let direction = direction.normalized();
    let lens = Camera { fov: 32., ..Camera::default() };
    let center = bounds.get_center();
    let eye = Eye::looking(center + direction, center, lens);
    let (up, side) = ((16f64.to_radians()).tan(), (16f64.to_radians()).tan() * aspect);
    // The corner that needs the most distance decides, both ways.
    let mut distance = 0f64;
    for i in 0..8 {
        let corner = bounds.get_endpoint(i) - center;
        let local = eye.place.basis.inverse() * corner;
        distance = distance.max(local.z() + (local.y().abs() / up).max(local.x().abs() / side));
    }
    let distance = (distance * 1.12).max(0.2);
    let far = (distance * 4. + bounds.size.length() * 2.).max(100.) as f32;
    let lens = Camera { near: (distance * 0.01).max(0.01) as f32, far, ..lens };
    Eye::looking(center + direction * distance, center, lens)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Host;
    use crate::picture::Shot;
    use crate::session::Session;
    use crate::{Frame, Game, Mouse, Start, Step};
    use agentengine_platform::Input;
    use agentengine_reflect::json;
    use std::time::Duration;

    /// Somebody who looks around.
    #[derive(Clone, Reflect)]
    struct Gaze {
        world: World,
        view: View,
        free: bool,
    }
    impl Game for Gaze {
        const NAME: &str = "gaze";
        type Command = [f32; 2];
        fn new(start: &mut Start) -> Result<Self> {
            let mut world = start.world();
            let thing = world.spawn("thing");
            world.with(thing, crate::Mesh::cube(1.));
            Ok(Self { world, view: View { arm: 3., ..View::default() }, free: false })
        }
        fn step(&mut self, step: &mut Step<[f32; 2]>) {
            step.commands.iter().for_each(|[yaw, pitch]| self.view.turn(*yaw, *pitch));
        }
        fn controls(&self, input: &Controls, send: &mut Vec<[f32; 2]>) {
            send.extend(self.view.turned(input));
        }
        fn world(&self) -> Option<&World> {
            Some(&self.world)
        }
        fn mouse(&self) -> Mouse {
            if self.free { Mouse::Visible } else { Mouse::Captured }
        }
        fn view(&self) -> Option<View> {
            Some(self.view)
        }
        fn draw(&self, frame: &mut Frame) {
            frame.look_along(frame.view.eye(Vec3::ZERO), frame.view, 70.);
        }
    }

    #[test]
    fn a_plan_shows_a_room_without_its_ceiling() {
        let mut host = Host::<Gaze>::new(Session::new(1, None, std::env::temp_dir().join("no such folder")).unwrap());
        let world = &mut host.session.state.game.world;
        let ceiling = world.spawn("ceiling");
        world.with(ceiling, crate::Mesh::Box { size: Vec3::new(9., 0.2, 9.) });
        world.with(ceiling, agentengine_world::Transform::at(Vec3::new(0., 3., 0.)));
        let mut seen = |view: &str| {
            let sight = Sight::parse(&view.into(), host.session.world()).unwrap();
            let told = host.inspect(&Shot { sight, ..Shot::new([320, 180]) }, 9).unwrap();
            let names =
                told["entities"].as_array().unwrap().iter().map(|one| one["entity"].as_str().unwrap().to_owned());
            names.collect::<Vec<_>>()
        };
        assert_eq!((seen("top"), seen("plan:thing")), (vec!["ceiling".to_owned()], vec!["thing".to_owned()]));
        let nobody = Sight::parse(&"plan".into(), host.session.world()).unwrap_err().to_string();
        assert!(nobody.contains("such as `plan:door`"), "{nobody}");
    }

    /// The mouse moves evenly. Then so does what the player sees, however often the screen shows a picture.
    #[test]
    fn a_view_turns_evenly_on_every_screen() {
        for pictures in [48., 60., 75., 144.] {
            let mut host =
                Host::<Gaze>::new(Session::new(1, None, std::env::temp_dir().join("no such folder")).unwrap());
            host.session.smooth = true;
            host.session.controls.capture(true);
            host.session.controls.input(&Input::Resize { width: 3200, height: 1800, scale: 2. });
            let mut clock = agentengine_sim::Clock::default();
            let (mut last, step) = (0., 2400. / pictures);
            for picture in 1..200 {
                let delta = Vec2::new(-2. * step as f32, 0.);
                host.session.controls.input(&Input::Move { at: Vec2::ZERO, delta });
                for _ in 0..clock.advance(Duration::from_secs_f64(1. / pictures)).steps {
                    host.session.step();
                }
                let mut shot = Shot::new([320, 180]);
                (shot.exact, shot.weight) = (false, clock.fraction());
                shot.motion = host.session.controls.unseen(shot.weight);
                let eye = host.prepare(&shot).unwrap().eye.unwrap();
                let yaw = eye.place.basis.z().x().atan2(eye.place.basis.z().z()).to_degrees();
                let turned = wrapf((yaw - last) as f32, -180., 180.);
                assert!((f64::from(turned) - step * 0.07).abs() < 2e-3, "{pictures} Hz, picture {picture}: {turned}");
                assert!((eye.place.origin - eye.place.basis.z() * 3.).length() < 1e-4, "it goes around the player");
                last = yaw;
            }
            // A menu frees the mouse. Then it turns nothing, and agents see the state alone.
            host.session.state.game.free = true;
            let mut shot = Shot::new([320, 180]);
            shot.motion = Vec2::new(500., 0.);
            let eye = host.prepare(&shot).unwrap().eye.unwrap();
            assert_eq!(
                eye,
                Eye::along(
                    host.session.state.game.view.eye(Vec3::ZERO),
                    &host.session.state.game.view,
                    Camera::fov(70.)
                )
            );
        }
    }

    #[test]
    fn a_point_and_its_ray_agree() {
        let size = Vec2::new(1600., 900.);
        for lens in [Camera::fov(60.), Camera::ortho(12.)] {
            let eye = Eye::looking(Vec3::new(3., 4., 9.), Vec3::UP, lens);
            let point = Vec3::new(-1., 0.5, 2.);
            let at = eye.project(point, size).unwrap();
            let (from, direction) = eye.ray(at, size);
            let along = (point - from).dot(direction);
            assert!((from + direction * along - point).length() < 1e-3, "{lens:?}");
            let middle = eye.project(Vec3::UP, size).unwrap();
            assert!((middle - size * 0.5).length() < 1e-2);
        }
        let eye = Eye::looking(Vec3::ZERO, Vec3::FORWARD, Camera::default());
        assert_eq!(eye.project(Vec3::new(0., 0., 5.), size), None);
        assert!(eye.project_line(Vec3::new(0., 0., 5.), Vec3::new(0., 1., -5.), size).is_some());
    }

    #[test]
    fn a_fitted_view_holds_the_whole_box() {
        let bounds = Aabb { position: Vec3::new(-3., 0., -1.), size: Vec3::new(9., 2., 4.) };
        for (name, direction) in SIDES {
            for aspect in [0.5, 1.8] {
                let eye = fit(bounds, direction, aspect);
                let size = Vec2::new((100. * aspect) as f32, 100.);
                let mut most = 0f64;
                for i in 0..8 {
                    let at = eye.project(bounds.get_endpoint(i), size).unwrap();
                    assert!(at.x >= 0. && at.y >= 0. && at.x <= size.x && at.y <= size.y, "{name} {at:?}");
                    most = most.max((at.x() / size.x() - 0.5).abs()).max((at.y() / size.y() - 0.5).abs());
                }
                assert!(most > 0.35, "{name} is small: {most}");
            }
        }
    }

    #[test]
    fn views_are_named_or_placed() {
        let mut world = World::new();
        world.spawn("player");
        let parse = |value: Value| Sight::parse(&value, Some(&world));
        assert_eq!(parse(json!("player")).unwrap(), Sight::Entity("player".into()));
        assert_eq!(parse(json!("game")).unwrap(), Sight::Game);
        assert!(parse(json!("playr")).unwrap_err().fix.contains("`player`"));
        assert!(matches!(parse(json!({"eye": [1, 2, 3], "entity": "player"})), Ok(Sight::Free { .. })));
        assert!(matches!(parse(json!(r#"{"eye": [1, 2, 3]}"#)), Ok(Sight::Free { .. })));
        assert!(parse(json!({"eyes": [1, 2, 3]})).is_err() && parse(json!({"eye": [1, 2]})).is_err());
        assert_eq!(moment("top+30"), ("top", Some(30)));
        assert_eq!(moment("+0"), ("", Some(0)));
        assert_eq!(moment("a+b"), ("a+b", None));
    }
}
