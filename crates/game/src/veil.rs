//! What is between the eye and whom it follows fades, so that a roof or a tree hides nobody.
//!
//! How much is left of a thing follows from where it, the eye and the target are, and from nothing that was before. So
//! equal states give equal pictures, and it is soft because all of them move softly.
use agentengine_core::math::scalar::smoothstep;
use agentengine_core::{Aabb, Transform3D, Vec3};
use agentengine_reflect::{Component, Reflect};
use agentengine_world::{Entity, World};

/// How a thing fades with all its parts when it is between the eye and whom a [`Rig`](crate::Rig) with `fades` follows.
/// What is without this does so by itself, each part for itself. For the roof of a house: `fades = { above = true }` on
/// the entity whose parts it consists of.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Fades {
    /// How much of it is left then. 1 never fades.
    #[reflect(min = 0, max = 1)]
    pub to: f32,
    /// It also fades as a whole while the target is below it, with all that stands on it: people, lamps and flames too.
    pub above: bool,
    /// For a tree, which is wide above and thin below: inside of its box it fades only for an eye that is higher than
    /// its top, so that its crown hides nobody and an eye below it sees it as it is.
    #[reflect(added)]
    pub crown: bool,
}

impl Default for Fades {
    fn default() -> Self {
        Self { to: LEFT, above: false, crown: false }
    }
}

const LEFT: f32 = 0.15;
/// What ends lower than this over the feet hides nobody.
const LOW: f64 = 0.3;
/// The middle of the target, and what is closer than this to it is beside it and not before it.
const MIDDLE: f64 = 0.9;
const BESIDE: f64 = 0.5;

/// From the eye to whom it follows.
#[derive(Clone, Copy, Debug)]
pub struct Line {
    pub eye: Vec3,
    /// Where the target stands.
    pub feet: Vec3,
    /// How far around the line things fade, in metres.
    pub radius: f64,
}

impl Line {
    /// How much is left of something without [`Fades`]: its box, before `place`.
    pub fn left(&self, place: Transform3D, bounds: Aabb) -> f32 {
        let world = crate::stage::around(place, bounds);
        let feet = f64::from(self.feet.y);
        let middle = self.feet + Vec3::new(0., MIDDLE as f32, 0.);
        if f64::from(world.end().y) < feet + LOW || world.has_point(middle) {
            return 1.;
        }
        self.mixed(LEFT, self.between(place, bounds))
    }

    /// The same for a thing with [`Fades`], which has this box with all its parts.
    pub fn left_of(&self, own: Fades, whole: Aabb) -> f32 {
        if own.to >= 1. || f64::from(whole.end().y) < f64::from(self.feet.y) + LOW {
            return 1.;
        }
        let mut gone = self.between(Transform3D::IDENTITY, whole);
        if own.crown && whole.has_point(self.feet + Vec3::new(0., MIDDLE as f32, 0.)) {
            gone *= smoothstep(0., 1., f64::from(self.eye.y) - f64::from(whole.end().y));
        }
        let (under, up) = if own.above { self.under(whole) } else { (0., 0.) };
        self.mixed(own.to, gone * (1. - under) + under * up)
    }

    /// Whether the target is in a storey and not below it, so that each of its parts fades for itself.
    pub fn is_in(&self, whole: Aabb) -> bool {
        let (under, up) = self.under(whole);
        under > 0. && up < 1. && f64::from(whole.end().y) >= f64::from(self.feet.y) + LOW
    }

    /// How far the target is between the sides of a box, seen from above, and how far below it, both from 0 to 1.
    fn under(&self, whole: Aabb) -> (f64, f64) {
        let (from, to, at) = (whole.position, whole.end(), self.feet);
        let sides = [at.x - from.x, to.x - at.x, at.z - from.z, to.z - at.z].map(f64::from);
        let inside = sides.into_iter().fold(f64::MAX, f64::min);
        // Soft for whoever climbs the stairs.
        (smoothstep(-0.4, 0.5, inside), smoothstep(0.6, 1.4, f64::from(from.y) - f64::from(at.y)))
    }

    fn mixed(&self, to: f32, gone: f64) -> f32 {
        1. - (1. - to.clamp(0., 1.)) * gone as f32
    }

    /// From 0 for what is beside the line to 1 for what it goes through. Close to the target the line is thin, so that
    /// a barrel beside somebody stays.
    fn between(&self, place: Transform3D, bounds: Aabb) -> f64 {
        let middle = self.feet + Vec3::new(0., MIDDLE as f32, 0.);
        let far = (middle - self.eye).length();
        if far <= BESIDE || !bounds.is_finite() {
            return 0.;
        }
        let end = middle + (self.eye - middle) * (BESIDE / far);
        let back = place.affine_inverse();
        let (from, to) = (back * self.eye, back * end);
        if !from.is_finite() || !to.is_finite() {
            return 0.;
        }
        // In metres of the world, whatever its scale is.
        let scale = place.basis.get_scale().abs();
        let away = |t: f64| {
            let at = from + (to - from) * t;
            let out = |v: f32, low: f32, size: f32| f64::from((low - v).max(v - low - size).max(0.));
            let (low, size) = (bounds.position, bounds.size);
            let x = out(at.x, low.x, size.x) * f64::from(scale.x);
            let y = out(at.y, low.y, size.y) * f64::from(scale.y);
            let z = out(at.z, low.z, size.z) * f64::from(scale.z);
            (x * x + y * y + z * z).sqrt()
        };
        // The distance from a box has one lowest place along a line.
        let (mut low, mut high) = (0., 1.);
        for _ in 0..18 {
            let (a, b) = (low + (high - low) / 3., high - (high - low) / 3.);
            if away(a) <= away(b) { high = b } else { low = a }
        }
        let near = (low + high) / 2.;
        let from_target = BESIDE + (far - BESIDE) * (1. - near);
        let radius = self.radius * (from_target / (self.radius * 2.)).clamp(0.2, 1.);
        1. - smoothstep(radius * 0.4, radius, away(near))
    }
}

/// The entity above this one, or itself, that says how it fades.
pub fn holder(world: &World, entity: Entity) -> Option<(Entity, Fades)> {
    std::iter::successors(Some(entity), |one| world.parent(*one)).find_map(|one| Some((one, *world.get::<Fades>(one)?)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_core::Basis;

    fn cube(x: f32, y: f32, z: f32, size: f32) -> (Transform3D, Aabb) {
        let place = Transform3D { basis: Basis::IDENTITY, origin: Vec3::new(x, y, z) };
        (place, Aabb::new(Vec3::splat(-size / 2.), Vec3::splat(size)))
    }

    #[test]
    fn what_is_in_the_way_fades_and_nothing_else() {
        let line = Line { eye: Vec3::new(0., 8., 6.), feet: Vec3::ZERO, radius: 1. };
        let left = |x, y, z, size| {
            let (place, bounds) = cube(x, y, z, size);
            line.left(place, bounds)
        };
        assert!((left(0., 4., 2.8, 1.) - LEFT).abs() < 1e-3, "in the way");
        assert_eq!(left(3., 4., 2.8, 1.), 1., "beside the line");
        assert_eq!(left(0., -0.5, 0., 1.), 1., "the ground");
        assert_eq!(left(0.9, 0.5, 0., 1.), 1., "a crate beside the target");
        assert_eq!(left(0., 2., 0., 20.), 1., "a hall around the target");
        // Softly from one to the other.
        let mut last = LEFT;
        for step in 0..40 {
            let now = left(0.5 + step as f32 * 0.04, 4., 2.8, 1.);
            assert!(now >= last - 1e-4 && now - last < 0.12, "{last} {now}");
            last = now;
        }
        assert_eq!(last, 1.);
    }

    #[test]
    fn a_roof_is_gone_for_whoever_stands_below_it() {
        let roof = Aabb::new(Vec3::new(-3., 3., -3.), Vec3::new(6., 1., 6.));
        let line =
            |x: f32, eye: Vec3| Line { eye: eye + Vec3::new(x, 0., 0.), feet: Vec3::new(x, 0., 0.), radius: 0.6 };
        let above = Fades { to: 0., above: true, ..Fades::default() };
        // The eye looks in from the side, below the roof.
        let low = Vec3::new(0., 1., 8.);
        assert_eq!(line(0., low).left_of(above, roof), 0.);
        assert_eq!(line(0., low).left_of(Fades::default(), roof), 1.);
        assert_eq!(line(5., low).left_of(above, roof), 1.);
        assert_eq!(line(0., Vec3::new(0., 9., 5.)).left_of(Fades { to: 1., ..above }, roof), 1.);
    }

    #[test]
    fn a_crown_hides_nobody_who_stands_below_it() {
        let tree = Aabb::new(Vec3::new(-3., 0., -3.), Vec3::new(6., 7., 6.));
        let line =
            |at: f32, eye: Vec3| Line { eye: eye + Vec3::new(at, 0., 0.), feet: Vec3::new(at, 0., 0.), radius: 1. };
        let (high, behind) = (Vec3::new(0., 14., 10.), Vec3::new(0., 2.5, 5.));
        let crown = Fades { crown: true, ..Fades::default() };
        assert!((line(1., high).left_of(crown, tree) - LEFT).abs() < 1e-3, "it hides whoever is below it");
        assert_eq!(line(1., behind).left_of(crown, tree), 1., "an eye behind somebody is below it too");
        assert_eq!(line(8., high).left_of(crown, tree), 1.);
        assert_eq!(line(1., high).left(Transform3D::IDENTITY, tree), 1., "without `fades` it is a hall");
    }

    #[test]
    fn a_storey_comes_back_softly_for_whoever_climbs_up_to_it() {
        let storey = Aabb::new(Vec3::new(-6., 2.9, -6.), Vec3::new(12., 3.1, 12.));
        let above = Fades { to: 0., above: true, ..Fades::default() };
        let climbed = |y: f32| {
            let line = Line { eye: Vec3::new(0., y + 9., 5.), feet: Vec3::new(0., y, 0.), radius: 1. };
            (line.left_of(above, storey), line.is_in(storey))
        };
        assert_eq!((climbed(0.), climbed(3.)), ((0., false), (1., true)));
        let mut last = 0.;
        for step in 0..=30 {
            let (now, _) = climbed(step as f32 * 0.1);
            assert!(now >= last && now - last < 0.25, "{last} {now}");
            last = now;
        }
    }
}
