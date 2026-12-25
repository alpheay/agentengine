//! A part of a picture, large and sharp: around an entity, or a rectangle.
use crate::game::Game;
use crate::host::Host;
use crate::inspect::outline;
use crate::picture::{Composed, Part, Shot, only_drawn};
use crate::plane;
use crate::view::Sight;
use agentengine_core::{Fault, Rect2, Result, Vec2, Vec3};
use agentengine_sprite as sprite;
use agentengine_world::{Entity, Transform2, World};

/// Left, top, right and bottom, in pixels.
pub type Bounds = [f32; 4];

/// The long side of a part that nobody gave a size, in pixels.
const LARGE: f64 = 1024.;
/// Nothing gets larger by itself, however far away it is.
const MOST: f64 = 24.;
/// The largest side of the picture that a part is cut out of.
const LIMIT: f64 = 32_768.;

/// Which part of a picture somebody wants to see.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Closeup {
    /// An entity, with all that hangs on it.
    pub around: Option<String>,
    /// Left, top, width and height, in the pixels of the whole picture.
    pub crop: Option<[f64; 4]>,
    /// So many times as large as there. Without one it is as large as it is useful.
    pub zoom: Option<f64>,
}

/// Whether an entity is `top`, or hangs on it.
pub fn belongs(world: &World, entity: Entity, top: Entity) -> bool {
    std::iter::successors(Some(entity), |one| world.parent(*one)).any(|one| one == top)
}

/// Both together.
pub fn join(a: Bounds, b: Bounds) -> Bounds {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// A box with some of what is around it, `more` times its long side at each side. It has a shape that can be looked at,
/// and lies in the picture.
pub fn grown([left, top, right, bottom]: Bounds, more: f32, size: [u32; 2]) -> Bounds {
    let whole = size.map(|side| side as f32);
    let by = (right - left).max(bottom - top) * more * 2.;
    let (w, h) = ((right - left + by).max(24.), (bottom - top + by).max(24.));
    let sides = [w.max(h * 0.6).min(whole[0]), h.max(w * 0.5).min(whole[1])];
    let at = |i: usize, middle: f32| (middle - sides[i] * 0.5).clamp(0., whole[i] - sides[i]);
    let (x, y) = (at(0, (left + right) * 0.5), at(1, (top + bottom) * 0.5));
    [x, y, x + sides[0], y + sides[1]]
}

/// This box of a picture, so many times as large. All parts of a film have the same size, so it is given.
pub fn part([left, top, ..]: Bounds, sides: [u32; 2], zoom: f64, size: [u32; 2]) -> Part {
    let mut part = Part { corner: [0; 2], size: sides, zoom };
    let whole = part.whole(size);
    part.size = [sides[0].clamp(1, whole[0]), sides[1].clamp(1, whole[1])];
    let at = |i: usize, v: f32| ((f64::from(v) * zoom).round().max(0.) as u32).min(whole[i] - part.size[i]);
    part.corner = [at(0, left), at(1, top)];
    part
}
/// How many pixels a box has when it is so many times as large.
pub fn sides([left, top, right, bottom]: Bounds, zoom: f64) -> [u32; 2] {
    [right - left, bottom - top].map(|side| (f64::from(side) * zoom).round().max(1.) as u32)
}

/// The nearest zoom at which the pixels of the art stay equally large, and not more than `zoom` if there is one.
pub fn fitting(picture: &Composed, zoom: f64) -> f64 {
    match picture.look.and_then(|look| look.grain()) {
        // The look is that of a picture without a zoom.
        Some(grain) => ((zoom * grain + 1e-6).floor().max(1.)) / grain,
        None => zoom,
    }
}

impl<G: Game> Host<G> {
    /// The box of an entity and of all that hangs on it, in the pixels of a picture of `size` that was described just
    /// now. It can lie outside. `None` for one that shows nothing and has no place either.
    pub fn bounds(&self, picture: &Composed, who: Entity, size: [u32; 2]) -> Option<Bounds> {
        let live = self.session.live();
        let world = live.world?;
        let times = size[1] as f32 / picture.size[1].max(1) as f32;
        let wanted = |one: Entity| belongs(world, one, who);
        let space = picture.eye.as_ref().and_then(|eye| outline(&self.composer.stage, eye, size, wanted));
        let art = self.composer.library.art();
        let flat = picture.plane(live, &art).and_then(|shot| {
            let own = sprite::inspect(&shot).into_iter();
            let own = own.filter(|one| one.sight != sprite::Sight::Invisible && wanted(one.entity));
            own.map(|one| one.rect).filter(|rect| rect.is_finite()).reduce(Rect2::merge)
        });
        let flat = flat.map(|rect| {
            let end = rect.end();
            [rect.position.x, rect.position.y, end.x, end.y].map(|v| v * times)
        });
        let seen = space.into_iter().chain(flat).reduce(join);
        seen.or_else(|| {
            // It shows nothing, but it is somewhere.
            let around = |at: Vec2, half: f32| [at.x - half, at.y - half, at.x + half, at.y + half];
            let pixels = Vec2::new(size[0] as f32, size[1] as f32);
            if let (Some(eye), false) = (&picture.eye, plane::is_flat(world, who)) {
                world.get::<agentengine_world::Transform>(who)?;
                let place = self.session.places.global(world, who, 1.).origin;
                let (at, above) = (eye.project(place, pixels)?, eye.project(place + Vec3::UP, pixels)?);
                return Some(around(at, ((at - above).length() * 0.5).max(8.) as f32));
            }
            world.get::<Transform2>(who)?;
            let at = self.session.places.flat(world, who, 1.).position;
            let at = match (picture.look, picture.flat) {
                (Some(look), _) => look.to_screen(at),
                (None, Some(flat)) => picture.place * flat.to_canvas(at),
                _ => return None,
            };
            Some(around(at * f64::from(times), size[1] as f32 * 0.08))
        })
    }

    /// The entity with this name.
    pub fn entity(&self, name: &str) -> Result<Entity> {
        let Some(world) = self.session.world() else {
            return Err(Fault::new("this game has no entities").fix("give a rectangle in pixels: `--crop X,Y,W,H`"));
        };
        world.find(name).ok_or_else(|| {
            let names: Vec<String> = world.entities().map(|one| world.label(one)).collect();
            Fault::new(format!("there is no entity `{name}`"))
                .fix(agentengine_reflect::closest(name, names.iter().map(String::as_str)))
        })
    }

    /// The same picture, but only the part that is wanted.
    pub fn close_up(&mut self, shot: Shot, closeup: &Closeup) -> Result<Shot> {
        if *closeup == Closeup::default() {
            return Ok(shot);
        }
        if let Sight::Alone(what) = &shot.sight {
            return Err(only_drawn(what).fix("take it without a part, and larger: `--size 1920x1080`"));
        }
        let size = shot.size;
        let [w, h] = size.map(|side| side as f32);
        // From here the numbers of the picture are known, without drawing it.
        let picture = self.look_only(|host| host.compose(&shot))?;
        let bounds = match (&closeup.around, closeup.crop) {
            (Some(_), Some(_)) => return Err(Fault::new("`around` and `crop` exclude each other")),
            (Some(name), None) => {
                let who = self.entity(name)?;
                let view = || format!("look at it with `shot --view {name}`");
                let bounds = self.bounds(&picture, who, size).ok_or_else(|| {
                    Fault::new(format!("`{name}` is not in the picture: it is behind the camera, or has no place"))
                        .fix(view())
                })?;
                let place = match bounds {
                    [_, _, right, _] if right <= 0. => Some("left of"),
                    [left, ..] if left >= w => Some("right of"),
                    [_, _, _, bottom] if bottom <= 0. => Some("above"),
                    [_, top, ..] if top >= h => Some("below"),
                    _ => None,
                };
                if let Some(place) = place {
                    return Err(Fault::new(format!("`{name}` is not in the picture, but {place} it")).fix(view()));
                }
                let [left, top, right, bottom] = bounds;
                grown([left.max(0.), top.max(0.), right.min(w), bottom.min(h)], 0.25, size)
            }
            (None, Some([x, y, width, height])) => {
                let all = [x, y, x + width, y + height].map(|v| v as f32);
                let bounds = [all[0].max(0.), all[1].max(0.), all[2].min(w), all[3].min(h)];
                // Half a pixel is no part, and neither is a number that is none.
                if !(bounds[2] - bounds[0] >= 1. && bounds[3] - bounds[1] >= 1.) {
                    return Err(Fault::new(format!("this rectangle is not in the picture of {w}x{h} pixels")).fix(
                        "give the pixels from the left and the top, then width and height: `--crop 400,200,320,180`",
                    ));
                }
                bounds
            }
            (None, None) => {
                let half = |side: f32| side / closeup.zoom.unwrap_or(1.).max(1.) as f32 * 0.5;
                [w * 0.5 - half(w), h * 0.5 - half(h), w * 0.5 + half(w), h * 0.5 + half(h)]
            }
        };
        let long = f64::from((bounds[2] - bounds[0]).max(bounds[3] - bounds[1]));
        let zoom = match closeup.zoom {
            None => fitting(&picture, (LARGE / long).clamp(1., MOST)),
            Some(zoom) => {
                let most = (LIMIT / f64::from(size[0].max(size[1]))).min(4096. / long).floor();
                if !(1. ..=most.max(1.)).contains(&zoom) {
                    let cause = format!("a zoom of {zoom} does not go here");
                    return Err(Fault::new(cause).fix(format!("use a number from 1 to {}", most.max(1.))));
                }
                zoom
            }
        };
        Ok(Shot { part: Some(part(bounds, sides(bounds, zoom), zoom, size)), ..shot })
    }
}
