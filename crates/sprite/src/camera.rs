//! The camera of a flat world, how it follows, and the way from the world to the picture and back.
use crate::sprite::{global_from, global2};
use agentengine_core::math::real;
use agentengine_core::{Color, Rect2, Transform2D, Vec2};
use agentengine_reflect::{Component, Reflect};
use agentengine_world::{Entity, Transform2, World};

/// Shows the world around its entity. The first visible one in the world is used.
///
/// ```
/// # use agentengine_sprite::*; use agentengine_world::*; use agentengine_core::rect2;
/// # let mut world = World::new(); let hero = world.spawn("hero");
/// let camera = world.spawn("camera");
/// let look = Camera2 { height: 12., follow: Some(hero), limits: Some(rect2(0., 0., 200., 30.)), ..Camera2::default() };
/// world.with(camera, Transform2::default()).with(camera, look);
/// ```
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
#[component(name = "camera2")]
pub struct Camera2 {
    /// How many units of the world can be seen from top to bottom. The width follows from the window.
    #[reflect(min = 0.001)]
    pub height: f32,
    /// So many can always be seen from left to right: a narrow window shows more above and below instead. 0 is off.
    #[reflect(min = 0, added)]
    pub width: f32,
    /// 2 shows everything twice as large.
    #[reflect(min = 0.001)]
    pub zoom: f32,
    pub pixel_perfect: PixelPerfect,
    /// For `pixel_perfect`: how many pixels of the art are one unit of the world.
    #[reflect(min = 0.01)]
    pub pixels_per_unit: f32,
    /// Nothing outside can be seen, as long as it is larger than the picture.
    pub limits: Option<Rect2>,
    /// What lies behind everything. Lamps shine on it like on all that is lit.
    pub background: Color,
    pub active: bool,

    /// [`follow`] moves the camera after this entity.
    pub follow: Option<Entity>,
    /// Added to the place of what it follows.
    pub offset: Vec2,
    /// Width and height of a field in the middle, in which the entity moves without the camera.
    #[reflect(min = 0)]
    pub dead_zone: Vec2,
    /// Seconds until half of the way is done. 0 follows at once.
    #[reflect(min = 0)]
    pub smoothing: f32,
    /// Whether it has reached what it follows for the first time. The first step jumps there.
    #[reflect(memory)]
    pub arrived: bool,

    /// How hard the camera shakes now, from 0 to 1. It fades by itself. See [`shake`](Self::shake).
    #[reflect(min = 0, max = 1)]
    pub trauma: f32,
    /// The largest way to the side at a trauma of 1, in units.
    #[reflect(min = 0)]
    pub shake_size: f32,
    /// The largest turn at a trauma of 1.
    pub shake_degrees: f32,
    /// How long it takes from 1 to 0.
    #[reflect(min = 0.01)]
    pub shake_seconds: f32,
    /// How long it has been shaking altogether.
    #[reflect(memory)]
    pub shaken: f64,
}

/// How exactly the pixels of the art and those of the picture fit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum PixelPerfect {
    /// Any size. Pixels of the art are sharp, but not all equally large.
    #[default]
    Off,
    /// A pixel of the art is a whole number of pixels, and everything lies on their grid. The height
    /// that can be seen is only about `height`. What is turned, shapes, text and light stay fine.
    Snap,
    /// Like `snap`, but everything is drawn small and then enlarged. So also what is turned and all
    /// light has large pixels, as on an old console.
    Retro,
}

impl Default for Camera2 {
    fn default() -> Self {
        Self {
            height: 10.,
            width: 0.,
            zoom: 1.,
            pixel_perfect: PixelPerfect::Off,
            pixels_per_unit: 16.,
            limits: None,
            background: Color::new(0.11, 0.12, 0.16, 1.),
            active: true,
            follow: None,
            offset: Vec2::ZERO,
            dead_zone: Vec2::ZERO,
            smoothing: 0.1,
            arrived: false,
            trauma: 0.,
            shake_size: 0.5,
            shake_degrees: 0.,
            shake_seconds: 0.6,
            shaken: 0.,
        }
    }
}

impl Camera2 {
    /// Shows this many units from top to bottom.
    pub fn new(height: f32) -> Self {
        Self { height, ..Self::default() }
    }
    pub fn follow(mut self, entity: Entity) -> Self {
        self.follow = Some(entity);
        self
    }
    /// Shake more: 0.2 for a step of a giant, 1 for an explosion.
    pub fn shake(&mut self, trauma: f32) {
        self.trauma = (self.trauma + trauma).clamp(0., 1.);
    }
    /// How far it is moved and turned by the shaking.
    fn shaking(&self) -> (Vec2, f32) {
        if self.trauma <= 0. {
            return (Vec2::ZERO, 0.);
        }
        let hard = self.trauma * self.trauma;
        // Two waves whose lengths do not fit together look random and yet are smooth.
        let wave = |a: f64, b: f64, start: f64| {
            (0.6 * real::sin(self.shaken * a + start) + 0.4 * real::sin(self.shaken * b + start * 2.)) as f32
        };
        let way = Vec2::new(wave(71., 113., 0.3), wave(83., 127., 1.7));
        (way * f64::from(hard * self.shake_size), wave(67., 101., 2.9) * hard * self.shake_degrees)
    }
}

/// Moves all cameras after what they follow, and lets their shaking fade. Call it in the step, after
/// everything has moved.
pub fn follow(world: &mut World, seconds: f64) {
    follow_cuts(world, seconds, &[]);
}

/// The same after some entities were put somewhere else. A camera that follows one of them is there at once, without
/// gliding, and so is one that was put somewhere itself. Tells which cameras have jumped.
pub fn follow_cuts(world: &mut World, seconds: f64, cuts: &[Entity]) -> Vec<Entity> {
    let mut jumped = Vec::new();
    for entity in world.having::<&Camera2>() {
        let Some(camera) = world.get::<Camera2>(entity) else { continue };
        let target = camera.follow.filter(|goal| world.contains(*goal));
        let cut = !cuts.is_empty() && target.is_some_and(|goal| cuts.contains(&goal) || cuts.contains(&entity));
        if cut {
            jumped.push(entity);
        }
        let goal = target.map(|goal| global2(world, goal).origin);
        let place = global2(world, entity).origin;
        let mut way = Vec2::ZERO;
        if let Some(goal) = goal {
            let goal = goal + camera.offset;
            way = goal - place;
            if camera.arrived && !cut {
                let free = camera.dead_zone * 0.5;
                way -= way.clamp(-free, free);
                if camera.smoothing > 0. {
                    way *= 1. - real::pow(0.5, seconds / f64::from(camera.smoothing));
                }
            }
        }
        // Do not touch what stays as it is, so that a copy of the world stays cheap.
        if goal.is_some() && !camera.arrived || camera.trauma > 0. {
            let camera = world.get_mut::<Camera2>(entity).expect("it was just there");
            camera.arrived |= goal.is_some();
            if camera.trauma > 0. {
                camera.shaken += seconds;
                camera.trauma = (camera.trauma - seconds as f32 / camera.shake_seconds.max(0.01)).max(0.);
            }
        }
        if way != Vec2::ZERO {
            // The way is in the world, and the transform counts from the parent.
            let parent = world.parent(entity).map_or(Transform2D::IDENTITY, |parent| global2(world, parent));
            let way = parent.affine_inverse().basis_xform(way);
            match world.get_mut::<Transform2>(entity) {
                Some(transform) => transform.position += way,
                None => drop(world.insert(entity, Transform2::at(way))),
            }
        }
    }
    jumped
}

/// Where things were before the last step, so that a picture can show them between two steps.
///
/// Call [`remember`](Self::remember) before each step and give it to [`Shot::between`](crate::Shot::between).
#[derive(Clone, Debug, Default)]
pub struct Past {
    places: Vec<Option<(Entity, Transform2)>>,
    /// Those of the cameras, which a game can let glide from one room to the next.
    limits: Vec<(Entity, Rect2)>,
}

impl Past {
    pub fn remember(&mut self, world: &World) {
        self.places.iter_mut().for_each(|place| *place = None);
        for (entity, transform) in world.all::<Transform2>() {
            if entity.index() >= self.places.len() {
                self.places.resize(entity.index() + 1, None);
            }
            self.places[entity.index()] = Some((entity, *transform));
        }
        self.limits.clear();
        self.limits.extend(world.all::<Camera2>().filter_map(|(entity, camera)| Some((entity, camera.limits?))));
    }
    /// For what jumps to another place: it shall not be seen on the way.
    pub fn forget(&mut self, entity: Entity) {
        if let Some(place) = self.places.get_mut(entity.index()) {
            *place = None;
        }
        self.limits.retain(|(of, _)| *of != entity);
    }
    fn get(&self, entity: Entity) -> Option<&Transform2> {
        self.places.get(entity.index())?.as_ref().filter(|(of, _)| *of == entity).map(|(_, transform)| transform)
    }
}

/// A moment between two steps.
#[derive(Clone, Copy, Default)]
pub(crate) struct Moment<'a>(pub Option<(&'a Past, f64)>);

impl Moment<'_> {
    pub fn global(&self, world: &World, entity: Entity) -> Transform2D {
        let Some((past, weight)) = self.0 else { return global2(world, entity) };
        global_from(world, entity, |entity| {
            let now = world.get::<Transform2>(entity)?;
            Some(past.get(entity).map_or(*now, |before| before.between(now, weight)))
        })
    }
    fn limits(&self, entity: Entity, now: Option<Rect2>) -> Option<Rect2> {
        let (now, (past, weight)) = (now?, self.0?);
        let before = past.limits.iter().find(|(of, _)| *of == entity).map_or(now, |(_, limits)| *limits);
        let at = |from: Vec2, to: Vec2| if from == to { to } else { from.lerp(to, weight) };
        Some(Rect2::new(at(before.position, now.position), at(before.size, now.size)))
    }
}

/// A camera together with the size of a picture: where everything is in it.
///
/// A place in the picture is in pixels from the upper left. In the world Y is up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View2 {
    pub size: [u32; 2],
    /// The place in the world in the middle of the picture.
    pub center: Vec2,
    pub degrees: f32,
    /// Pixels for one unit of the world.
    pub scale: f32,
    pub background: Color,
    pub pixel_perfect: PixelPerfect,
    /// Pixels of the art in one unit.
    pub(crate) grid: f32,
    /// Of a [`part`](Self::part): the size of the whole picture, and where in it this one begins.
    whole: Option<([u32; 2], [u32; 2])>,
}

impl View2 {
    /// Only what lies in a rectangle of this picture, as it is there, also on the grid of the art. In pixels.
    pub fn part(self, corner: [u32; 2], size: [u32; 2]) -> Self {
        let (whole, first) = self.whole.unwrap_or((self.size, [0; 2]));
        Self { size, whole: Some((whole, [first[0] + corner[0], first[1] + corner[1]])), ..self }
    }
    /// The same picture, so many times as large. If its pixels shall fit those of the art, that has to be a whole number.
    pub fn enlarge(self, times: f64, size: [u32; 2]) -> Self {
        Self { size, scale: (f64::from(self.scale) * times) as f32, ..self }
    }
    /// How large a pixel of the art is, if all of them shall be equally large.
    pub fn grain(&self) -> Option<f64> {
        (self.pixel_perfect != PixelPerfect::Off).then(|| f64::from(self.enlarged()))
    }
    fn uncut(&self) -> ([u32; 2], [u32; 2]) {
        self.whole.unwrap_or((self.size, [0; 2]))
    }
    /// What of the world lies in the middle of the picture. For a part of one that is not `center`.
    pub fn focus(&self) -> Vec2 {
        match self.whole {
            Some(_) => self.to_world(Vec2::new(self.size[0] as f32, self.size[1] as f32) * 0.5),
            None => self.center,
        }
    }

    /// Without a camera in the world.
    pub fn new(center: Vec2, height: f32, size: [u32; 2]) -> Self {
        let camera = Camera2 { height, ..Camera2::default() };
        Self::through(&camera, None, center, 0., size, 1.)
    }

    /// The camera turned, counterclockwise.
    pub fn turned(self, degrees: f32) -> Self {
        Self { degrees, ..self }
    }

    /// The view of a camera, or without one the view of the first active camera. A world without a
    /// camera is seen from its middle.
    pub fn of(world: &World, camera: Option<Entity>, size: [u32; 2]) -> Self {
        Self::at(world, camera, size, Moment::default(), 1.)
    }

    pub(crate) fn at(world: &World, camera: Option<Entity>, size: [u32; 2], moment: Moment<'_>, shaking: f32) -> Self {
        let entity = camera.or_else(|| world.all::<Camera2>().find(|(_, camera)| camera.active).map(|(e, _)| e));
        let Some((entity, camera)) = entity.and_then(|e| Some((e, world.get::<Camera2>(e)?))) else {
            return Self::new(Vec2::ZERO, Camera2::default().height, size);
        };
        let place = moment.global(world, entity);
        let limits = moment.limits(entity, camera.limits).or(camera.limits);
        Self::through(camera, limits, place.origin, place.get_rotation().to_degrees() as f32, size, shaking)
    }

    fn through(
        camera: &Camera2,
        limits: Option<Rect2>,
        center: Vec2,
        degrees: f32,
        size: [u32; 2],
        shaking: f32,
    ) -> Self {
        let size = size.map(|n| n.max(1));
        let height = f64::from(camera.height / camera.zoom.max(0.001)).max(0.001);
        let mut scale = f64::from(size[1]) / height;
        if camera.width > 0. {
            scale = scale.min(f64::from(size[0]) * f64::from(camera.zoom.max(0.001)) / f64::from(camera.width));
        }
        let grid = camera.pixels_per_unit.max(0.01);
        if camera.pixel_perfect != PixelPerfect::Off {
            scale = (scale / f64::from(grid)).round().max(1.) * f64::from(grid);
        }
        let mut center = center;
        if let Some(limits) = limits {
            let limits = limits.abs();
            for axis in 0..2 {
                let half = (f64::from(size[axis]) / scale * 0.5) as f32;
                let (low, high) = (limits.position[axis] + half, limits.position[axis] + limits.size[axis] - half);
                center[axis] = if low <= high { center[axis].clamp(low, high) } else { (low + high) * 0.5 };
            }
        }
        // Also at a limit, which a small stage always is.
        let (way, turn) = camera.shaking();
        Self {
            size,
            center: center + way * f64::from(shaking),
            degrees: degrees + turn * shaking,
            scale: scale as f32,
            background: camera.background,
            pixel_perfect: camera.pixel_perfect,
            grid,
            whole: None,
        }
    }

    /// The place in the picture that everything counts from. On whole pixels, if the art shall be.
    pub(crate) fn middle(&self) -> Vec2 {
        let (size, corner) = self.uncut();
        let half = Vec2::new(size[0] as f32 * 0.5, size[1] as f32 * 0.5);
        let half = if self.pixel_perfect == PixelPerfect::Off { half } else { half.floor() };
        half - Vec2::new(corner[0] as f32, corner[1] as f32)
    }
    /// The place in the world that lies there.
    pub(crate) fn middle_of_world(&self) -> Vec2 {
        if self.pixel_perfect == PixelPerfect::Snap { self.on_grid(self.center) } else { self.center }
    }
    /// How many pixels of the picture are one of the art.
    pub(crate) fn enlarged(&self) -> f32 {
        (self.scale / self.grid).round().max(1.)
    }
    /// The nearest place on the grid of the art.
    pub(crate) fn on_grid(&self, place: Vec2) -> Vec2 {
        let grid = f64::from(self.grid);
        Vec2::new(((place.x() * grid).round() / grid) as f32, ((place.y() * grid).round() / grid) as f32)
    }

    /// From a place in the world to one in the picture.
    pub fn matrix(&self) -> Transform2D {
        let center = self.middle_of_world();
        let turned = if self.degrees == 0. {
            Transform2D::IDENTITY
        } else {
            Transform2D::from_rotation(-f64::from(self.degrees).to_radians(), Vec2::ZERO)
        };
        let scale = self.scale;
        let look = |v: Vec2| Vec2::new(v.x * scale, -v.y * scale);
        let (x, y) = (look(turned.x), look(turned.y));
        let flat = Transform2D::new(x, y, Vec2::ZERO);
        Transform2D { origin: self.middle() - flat.basis_xform(center), ..flat }
    }
    pub fn to_screen(&self, place: Vec2) -> Vec2 {
        // Subtract first, so that a place far from the middle of the world keeps its digits.
        let matrix = self.matrix();
        let zero = matrix.affine_inverse() * Vec2::ZERO;
        matrix.basis_xform(place - zero)
    }
    pub fn to_world(&self, pixel: Vec2) -> Vec2 {
        self.matrix().affine_inverse() * pixel
    }
    /// The smallest upright rectangle of the world around everything that can be seen.
    pub fn visible(&self) -> Rect2 {
        let picture = Rect2::new(Vec2::ZERO, Vec2::new(self.size[0] as f32, self.size[1] as f32));
        self.matrix().affine_inverse() * picture
    }

    /// As the world is drawn before it is shown: itself, and for `Retro` the small picture that is enlarged later.
    pub fn drawn(&self) -> Self {
        if self.pixel_perfect == PixelPerfect::Retro { self.small().0 } else { *self }
    }

    /// For `Retro`: the small picture, and where the first pixel of the large one lies in it, in pixels
    /// of the large one.
    pub(crate) fn small(&self) -> (Self, [i32; 2]) {
        let times = self.enlarged();
        let (whole, corner) = self.uncut();
        // One more at every side, because the large picture can begin within a pixel of the art.
        let size = whole.map(|n| ((n as f32 / times).ceil() as u32 + 3).next_multiple_of(2));
        let center = self.on_grid(self.center);
        let small = Self { size, center, scale: self.grid, pixel_perfect: PixelPerfect::Snap, whole: None, ..*self };
        let turned = Transform2D::from_rotation(-f64::from(self.degrees).to_radians(), Vec2::ZERO);
        let rest = turned.basis_xform(self.center - center) * f64::from(self.scale);
        let start = |axis: usize, rest: f32| {
            let middle = (whole[axis] / 2) as i32 - corner[axis] as i32;
            (size[axis] / 2) as i32 * times as i32 - middle + rest.round() as i32
        };
        (small, [start(0, rest.x), start(1, -rest.y)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_core::rect2;

    fn close(a: Vec2, b: Vec2) {
        assert!((a - b).length() < 1e-3, "{a:?} is not {b:?}");
    }

    #[test]
    fn a_part_keeps_every_place() {
        for pixel_perfect in [PixelPerfect::Off, PixelPerfect::Snap, PixelPerfect::Retro] {
            let camera = Camera2 { height: 10., pixel_perfect, pixels_per_unit: 16., ..Camera2::default() };
            let whole = View2::through(&camera, None, Vec2::new(5.03, 2.01), 8., [801, 401], 1.);
            let part = whole.part([500, 30], [160, 121]);
            for place in [Vec2::ZERO, Vec2::new(7., 3.)] {
                close(part.to_screen(place), whole.to_screen(place) - Vec2::new(500., 30.));
            }
            close(part.to_screen(part.focus()), Vec2::new(80., 60.5));
            let ((small, start), (same, from)) = (whole.small(), part.small());
            assert!(small == same && from == [start[0] + 500, start[1] + 30]);
        }
    }

    #[test]
    fn from_the_world_to_the_picture_and_back() {
        let view = View2::new(Vec2::new(5., 2.), 10., [200, 100]);
        close(view.to_screen(Vec2::new(5., 2.)), Vec2::new(100., 50.));
        close(view.to_screen(Vec2::new(6., 3.)), Vec2::new(110., 40.));
        assert!(view.visible().is_equal_approx(rect2(-5., -3., 20., 10.)));
        let turned = View2 { degrees: 90., ..view };
        // A camera that is turned to the left sees what is above it at its right.
        close(turned.to_screen(Vec2::new(5., 3.)), Vec2::new(110., 50.));
        for pixel in [Vec2::ZERO, Vec2::new(33., 71.)] {
            close(turned.to_screen(turned.to_world(pixel)), pixel);
        }
    }

    #[test]
    fn a_camera_follows_within_its_limits() {
        let mut world = World::new();
        let hero = world.spawn("hero");
        let eye = world.spawn("eye");
        world.with(hero, Transform2::at(Vec2::new(50., 0.)));
        let limits = Some(rect2(0., 0., 60., 40.));
        let camera = Camera2 { dead_zone: Vec2::new(4., 4.), smoothing: 0.5, limits, ..Camera2::new(10.) };
        world.with(eye, camera.follow(hero));
        let place = |world: &World| world.get::<Transform2>(eye).unwrap().position;
        follow(&mut world, 1. / 60.);
        assert_eq!(place(&world), Vec2::new(50., 0.), "the first step jumps");
        assert_eq!(View2::of(&world, None, [200, 100]).center, Vec2::new(50., 5.));

        world.get_mut::<Transform2>(hero).unwrap().position.x = 52.;
        follow(&mut world, 1. / 60.);
        assert_eq!(place(&world).x, 50., "inside of the dead zone");
        world.get_mut::<Transform2>(hero).unwrap().position.x = 62.;
        follow(&mut world, 0.5);
        assert!((place(&world).x - 55.).abs() < 1e-3, "half of the way to the edge of the zone");
        // The state goes on, and only the picture stops.
        assert_eq!(View2::of(&world, None, [200, 100]).center.x, 50.);
        // Limits that glide do so in each picture and not only in each step.
        let mut past = Past::default();
        past.remember(&world);
        world.get_mut::<Camera2>(eye).unwrap().limits = Some(rect2(-4., 0., 60., 40.));
        let seen = |weight: f64| View2::at(&world, None, [200, 100], Moment(Some((&past, weight))), 0.).center.x;
        assert_eq!([seen(0.), seen(0.25), seen(1.)], [50., 49., 46.]);
    }

    #[test]
    fn a_shake_fades_and_repeats_exactly() {
        let run = || {
            let mut world = World::new();
            let eye = world.spawn("eye");
            world.insert(eye, Camera2::default());
            world.get_mut::<Camera2>(eye).unwrap().shake(1.);
            let mut centers = Vec::new();
            for _ in 0..60 {
                follow(&mut world, 1. / 60.);
                centers.push(View2::of(&world, None, [160, 90]).center);
                let (art, center) = (crate::Art::default(), centers[centers.len() - 1]);
                let seen = |share: f32| crate::Shot::new(&world, &art, [160, 90]).shaking(share).look().center;
                assert_eq!((seen(1.), seen(0.), seen(0.5)), (center, Vec2::ZERO, center * 0.5));
            }
            centers
        };
        let centers = run();
        assert_eq!(centers, run());
        assert!(centers[0] != Vec2::ZERO && centers[59] == Vec2::ZERO);
    }

    #[test]
    fn perfect_pixels_are_whole() {
        let camera = Camera2 { pixel_perfect: PixelPerfect::Snap, ..Camera2::new(11.) };
        let view = View2::through(&camera, None, Vec2::new(0.333, 0.1), 0., [1281, 721], 1.);
        assert_eq!(view.scale, 64., "721 / 11 / 16 is about 4");
        let place = view.to_screen(Vec2::new(1.0 / 16., 3.));
        close(place, place.round());
    }

    #[test]
    fn a_narrow_window_shows_the_whole_width() {
        let camera = Camera2 { width: 12., ..Camera2::new(9.) };
        let scale = |size| View2::through(&camera, None, Vec2::ZERO, 0., size, 1.).scale;
        assert_eq!((scale([1600, 900]), scale([900, 900]), scale([600, 900])), (100., 75., 50.));
    }

    #[test]
    fn a_picture_between_two_steps() {
        let mut world = World::new();
        let ship = world.spawn("ship");
        let flag = world.spawn("flag");
        world.with(ship, Transform2::at(Vec2::ZERO)).with(flag, Transform2::at(Vec2::new(0., 2.)));
        world.attach(flag, Some(ship)).unwrap();
        let mut past = Past::default();
        past.remember(&world);
        world.get_mut::<Transform2>(ship).unwrap().position.x = 4.;
        let half = Moment(Some((&past, 0.5)));
        assert_eq!(half.global(&world, flag).origin, Vec2::new(2., 2.));
        past.forget(ship);
        assert_eq!(Moment(Some((&past, 0.5))).global(&world, flag).origin, Vec2::new(4., 2.));
    }
}
