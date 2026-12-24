//! The light and the background of a scene, from a mood.
use crate::look::{Mood, Sky};
use crate::view::Eye;
use agentengine_core::{Aabb, Color, Transform3D, Vec3};
use agentengine_render::library::{Grade, GradientSky};
use agentengine_render::{Directional, Environment, Fog, Material, Shadows, params};

params! {
    /// Of the shader `stars`.
    pub struct Stars("stars") {
        sun_color: Color = Color::WHITE,
        sun: Vec3 = Vec3::UP,
        sun_radius: f32 = 0.02,
    }
}

params! {
    /// Of the shader `studio`.
    pub struct Studio("studio") {
        background: Color = Color::WHITE,
        sun: Vec3 = Vec3::UP,
    }
}

/// The numbers behind a mood.
struct Numbers {
    /// Degrees above the horizon, and around from north by east.
    sun: [f32; 2],
    light: Color,
    energy: f32,
    ambient: Color,
    ambient_energy: f32,
    /// The upper, the horizon and the ground. A plain background has only the second.
    sky: Option<[Color; 2]>,
    horizon: Color,
    /// Where fog begins and where things vanish, compared to how far away the scene is.
    fog: [f32; 2],
    haze: f32,
    contact: f32,
    contrast: f32,
    glow: f32,
    vignette: f32,
}

fn numbers(mood: Mood) -> Numbers {
    let c = Color::rgb;
    let studio = Numbers {
        sun: [52., 228.],
        light: c(1., 0.97, 0.92),
        energy: 0.95,
        ambient: c(0.86, 0.9, 1.),
        ambient_energy: 0.62,
        sky: None,
        horizon: c(0.8, 0.82, 0.84),
        fog: [0.95, 2.4],
        haze: 1.,
        contact: 1.,
        contrast: 1.04,
        glow: 0.25,
        vignette: 0.22,
    };
    match mood {
        Mood::Studio => studio,
        Mood::Day => Numbers {
            sun: [48., 222.],
            light: c(1., 0.95, 0.84),
            energy: 1.25,
            ambient: c(0.66, 0.78, 0.98),
            ambient_energy: 0.52,
            sky: Some([c(0.2, 0.45, 0.8), c(0.63, 0.74, 0.83)]),
            horizon: c(0.72, 0.84, 0.94),
            fog: [2., 24.],
            haze: 0.9,
            contrast: 1.05,
            ..studio
        },
        Mood::Dusk => Numbers {
            sun: [9., 236.],
            light: c(1., 0.62, 0.34),
            energy: 1.25,
            ambient: c(0.62, 0.55, 0.82),
            ambient_energy: 0.4,
            sky: Some([c(0.2, 0.2, 0.42), c(0.72, 0.45, 0.38)]),
            horizon: c(0.98, 0.62, 0.42),
            fog: [2., 20.],
            haze: 0.85,
            glow: 0.5,
            ..studio
        },
        Mood::Night => Numbers {
            sun: [40., 210.],
            light: c(0.68, 0.78, 1.),
            energy: 0.34,
            ambient: c(0.45, 0.54, 0.82),
            ambient_energy: 0.16,
            sky: Some([c(0.02, 0.03, 0.08), c(0.055, 0.08, 0.15)]),
            horizon: c(0.07, 0.1, 0.19),
            fog: [2., 20.],
            haze: 0.9,
            glow: 0.7,
            ..studio
        },
        Mood::Overcast => Numbers {
            sun: [66., 215.],
            light: c(1., 0.99, 0.97),
            energy: 0.4,
            ambient: c(0.88, 0.92, 0.97),
            ambient_energy: 0.85,
            sky: Some([c(0.62, 0.67, 0.72), c(0.72, 0.77, 0.81)]),
            horizon: c(0.78, 0.81, 0.83),
            fog: [1.2, 12.],
            haze: 0.95,
            contrast: 1.,
            ..studio
        },
        Mood::Space => Numbers {
            sun: [28., 235.],
            light: c(1., 0.98, 0.95),
            energy: 1.5,
            ambient: c(0.5, 0.6, 0.9),
            ambient_energy: 0.07,
            horizon: c(0.004, 0.005, 0.012),
            fog: [0.; 2],
            haze: 0.,
            contact: 0.5,
            glow: 0.6,
            vignette: 0.1,
            ..studio
        },
    }
}

/// The direction from the scene to the sun.
fn towards([up, around]: [f32; 2]) -> Vec3 {
    let (up, around) = (f64::from(up).to_radians(), f64::from(around).to_radians());
    Vec3::new((up.cos() * around.sin()) as f32, up.sin() as f32, (-up.cos() * around.cos()) as f32)
}

/// As much brighter or darker than `usual` as `wanted` is.
fn blend(color: Color, wanted: Color, usual: Color) -> Color {
    let part = |c: f32, w: f32, u: f32| (c * w / u.max(1e-3)).min(1.);
    Color::new(part(color.r, wanted.r, usual.r), part(color.g, wanted.g, usual.g), part(color.b, wanted.b, usual.b), 1.)
}

/// Keeps the materials, so that a sun that moves costs nothing.
pub struct Weather {
    gradient: Material,
    stars: Material,
    studio: Material,
    grade: Material,
    /// What they were last set to.
    known: Option<Sky>,
}

impl Default for Weather {
    fn default() -> Self {
        Self {
            gradient: Material::new(GradientSky::default()),
            stars: Material::new(Stars::default()),
            studio: Material::new(Studio::default()),
            grade: Material::new(Grade::default()),
            known: None,
        }
    }
}

/// How the scene is lit, and how strongly its corners are darkened within how many metres.
pub struct Lit {
    pub environment: Environment,
    pub contact: [f32; 2],
}

impl Weather {
    /// `bounds` are those of the scene. They say how far shadows have to reach.
    pub fn light(&mut self, sky: &Sky, eye: &Eye, bounds: Option<Aabb>, fine: bool) -> Lit {
        let own = numbers(sky.mood);
        let sun = towards(sky.sun.unwrap_or(own.sun));
        let horizon = sky.color.unwrap_or(own.horizon);
        if self.known != Some(*sky) {
            self.known = Some(*sky);
            let [top, ground] = own.sky.unwrap_or([own.horizon; 2]);
            // A color of the game replaces the horizon and tints the rest.
            let tint = |c: Color| sky.color.map_or(c, |wanted| blend(c, wanted, own.horizon));
            let shine = own.light * f64::from((own.energy * sky.sun_energy).min(1.5));
            let set = self.gradient.set(GradientSky {
                top: tint(top),
                horizon,
                ground: tint(ground),
                sun_color: shine.with_alpha(1.),
                sun,
                sun_radius: 0.022,
            });
            let set = set.and_then(|()| {
                self.stars.set(Stars { sun_color: own.light * f64::from(sky.sun_energy), sun, sun_radius: 0.02 })
            });
            let set = set.and_then(|()| self.studio.set(Studio { background: horizon, sun }));
            let grade = Grade {
                exposure: sky.exposure,
                contrast: own.contrast,
                saturation: sky.saturation,
                vignette: own.vignette,
                glow: sky.glow.unwrap_or(own.glow),
                threshold: 0.92,
            };
            // They have the types that they were made with.
            let _ = set.and_then(|()| self.grade.set(grade));
        }
        // From the eye to the furthest thing, in steps, so that the shadows do not crawl while it moves.
        let far =
            bounds.map_or(20., |b| (0..8).map(|i| (b.get_endpoint(i) - eye.place.origin).length()).fold(0., f64::max));
        let step = |v: f64| 2f64.powf((v.log2() * 2.).ceil() * 0.5);
        let limit = f64::from(eye.lens.far);
        let distance = sky.shadow_distance.map_or_else(|| step(far * 1.05).clamp(6., 220.), f64::from).min(limit);
        let one = distance <= 45.;
        // Local +Z points to the sun.
        let level = if sun.y.abs() > 0.999 { Vec3::FORWARD } else { Vec3::UP };
        let pose = Transform3D::IDENTITY.looking_at(-sun, level).into();
        let lamp = Directional { pose, color: own.light, energy: own.energy * sky.sun_energy, ..Default::default() };
        let near = eye.lens.ortho.map_or_else(|| step(far.min(400.)) * 0.045, |height| f64::from(height) * 0.06);
        let fog = match sky.fog {
            Some(end) => Some([0., end]),
            // Everything is equally far away for a camera without perspective.
            None if eye.lens.ortho.is_some() => None,
            None => Some(own.fog.map(|part| (far.max(4.) * f64::from(part)) as f32)),
        };
        Lit {
            environment: Environment {
                background: horizon,
                ambient: own.ambient,
                ambient_energy: own.ambient_energy * sky.ambient,
                sky: match sky.mood {
                    Mood::Space if sky.color.is_none() => Some(self.stars.clone()),
                    Mood::Studio | Mood::Space => Some(self.studio.clone()),
                    _ => Some(self.gradient.clone()),
                },
                reflection: true,
                lens: Some(self.grade.clone()),
                fog: fog.filter(|[_, end]| *end > 0.).map(|[begin, end]| Fog {
                    color: horizon,
                    density: if sky.fog.is_some() { 1. } else { own.haze },
                    begin,
                    end,
                    ..Fog::default()
                }),
                // The soft shaders take the color of the sun from the fill light, see `soft.wgsl`.
                sun: Some(Directional { energy: 0., ..lamp }),
                fill: Some(Directional { layers: 0, ..lamp }),
                shadows: sky.shadows.then_some(Shadows {
                    split: if one { 1. } else { 0.22 },
                    distance,
                    fade: 0.85,
                    pancake: distance.min(60.),
                    bias: 0.012,
                    normal_bias: 1.,
                    opacity: 1.,
                }),
                ..Environment::default()
            },
            contact: if fine { [near as f32, own.contact] } else { [0.; 2] },
        }
    }
}
