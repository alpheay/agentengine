//! From where a game is heard, and how loud a sound is there.
use crate::game::{Place, Sound};
use agentengine_audio::{Listener, Spatial, linear_to_db};
use agentengine_core::{Basis, Transform3D, Vec2, Vec3};

/// The camera hears.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Ear {
    /// There was no picture yet, so everything is as loud as it was made.
    #[default]
    Nowhere,
    Space(Transform3D),
    /// The middle of the picture, and how many units of the world it is high.
    Flat {
        center: Vec2,
        height: f32,
    },
}

/// How a sound arrives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    /// 1 is as it was recorded.
    pub loud: f64,
    /// -1 is left and 1 is right.
    pub side: f64,
    /// In metres, or in units of a flat world. `None` for what is heard everywhere.
    pub distance: Option<f64>,
}

/// How far a sound carries in space if nobody says so.
const RANGE: f32 = 40.;

impl Ear {
    pub fn listener(&self) -> Listener {
        match *self {
            Self::Nowhere => Listener { position: Vec3::ZERO, basis: Basis::IDENTITY },
            Self::Space(place) => {
                let place = place.orthonormalized();
                Listener { position: place.origin, basis: place.basis }
            }
            // It sits in front of the picture, half as far away as that is high.
            Self::Flat { center, height } => {
                Listener { position: Vec3::new(center.x, center.y, height * 0.5), basis: Basis::IDENTITY }
            }
        }
    }

    /// What the mixer has to know about the place of a sound. `None` for one that is as loud everywhere.
    pub fn spatial(&self, sound: &Sound) -> Option<Spatial> {
        let range = sound.range;
        if range.is_some_and(|range| range <= 0.) {
            return None;
        }
        // However near it is, it is no louder than recorded.
        let usual = Spatial { max_db: linear_to_db(sound.volume), ..Spatial::default() };
        match (sound.place, *self) {
            (Place::At(position), Self::Space(_)) => {
                let range = range.unwrap_or(RANGE);
                Some(Spatial { position, unit_size: range * 0.2, max_distance: range, ..usual })
            }
            (Place::Flat(at), Self::Flat { height, .. }) => {
                let near = height * 0.5;
                let far = range.unwrap_or(height * 1.5).hypot(near);
                // So that the middle of the picture is as loud as recorded, though the ear is not there.
                let loss = linear_to_db(1. - near / far);
                Some(Spatial {
                    position: Vec3::new(at.x, at.y, 0.),
                    unit_size: near * 1.4,
                    max_distance: far,
                    max_db: usual.max_db - loss,
                    ..usual
                })
            }
            _ => None,
        }
    }

    pub fn hears(&self, sound: &Sound) -> Heard {
        let volume = f64::from(sound.volume);
        let Some(spatial) = self.spatial(sound) else {
            return Heard { loud: volume, side: 0., distance: None };
        };
        let listener = self.listener();
        let ([left, right], _) = spatial.gains(listener, linear_to_db(sound.volume));
        let (left, right) = (f64::from(left).powi(2), f64::from(right).powi(2));
        let both = left + right;
        let distance = match (sound.place, *self) {
            (Place::Flat(at), Self::Flat { center, .. }) => (at - center).length(),
            _ => (spatial.position - listener.position).length(),
        };
        let side = if both > 0. { (right - left) / both } else { 0. };
        Heard { loud: both.sqrt(), side, distance: Some(distance) }
    }
}

#[test]
fn what_is_near_is_louder_and_comes_from_its_side() {
    use agentengine_core::Quat;
    let sound = |place: Place, range| Sound { range, ..Sound::new("hit", place) };
    // Looking along -Z from ten metres behind the middle.
    let ear = Ear::Space(Transform3D { basis: Basis::IDENTITY, origin: Vec3::new(0., 0., 10.) });
    let at = |x: f32, z: f32, range| ear.hears(&sound(Place::At(Vec3::new(x, 0., z)), range));
    assert!(at(0., 8., None).loud > at(0., 0., None).loud && at(0., 0., None).loud > at(0., -20., None).loud);
    assert!(at(4., 6., None).side > 0.3 && at(-4., 6., None).side < -0.3 && at(0., 0., None).side.abs() < 0.01);
    assert_eq!((at(0., -5., Some(12.)).loud, at(0., -5., Some(12.)).distance), (0., Some(15.)));
    let everywhere = Heard { loud: 1., side: 0., distance: None };
    assert_eq!((at(0., -500., Some(0.)), ear.hears(&sound(Place::Everywhere, None))), (everywhere, everywhere));
    // Somebody who has turned around hears it on the other side.
    let back = Basis::from(Quat::from_axis_angle(Vec3::UP, std::f64::consts::PI));
    let turned = Ear::Space(Transform3D { basis: back, origin: Vec3::new(0., 0., 10.) });
    assert!(turned.hears(&sound(Place::At(Vec3::new(4., 0., 6.)), None)).side < -0.3);

    // A flat world, whatever its units are.
    for unit in [1., 100.] {
        let ear = Ear::Flat { center: Vec2::new(5. * unit, 0.), height: 12. * unit };
        let at = |x: f32| ear.hears(&sound(Place::Flat(Vec2::new(x * unit, 0.)), None));
        assert!((at(5.).loud - 1.).abs() < 0.1 && at(5.).side == 0., "{:?}", at(5.));
        assert!(at(12.).loud < 0.8 && at(12.).side > 0.3 && at(-3.).side < -0.3 && at(40.).loud == 0.);
        assert_eq!(at(12.).distance, Some(f64::from(7. * unit)));
    }
}
