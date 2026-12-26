//! Pictures inside the picture, all alive: `face:mira` is the face of an entity, `figure:mira` the whole of it and of
//! what it wears, both without the world around them, and `camera:mirror` what one of the cameras sees. Any image of an
//! interface or a canvas can have such a name. `face:mira#3c7d8c` and `figure:mira#2b2118` have that color behind them,
//! and `figure:mira@90` or `figure:mira@90#2b2118` is turned by so many degrees to its left.
use crate::library::Library;
use crate::look::Camera;
use crate::places::Places;
use crate::sky::{Lit, Weather};
use crate::stage::{Item, around};
use crate::view::Eye;
use agentengine_animation::{Animator, Poses};
use agentengine_canvas::{Canvas, Draw};
use agentengine_core::{Aabb, Basis, Color, Fault, Quat, Transform3D, Vec3, real};
use agentengine_reflect::closest;
use agentengine_world::{Entity, World};

/// Pixels of a side, for whoever does not say how large the image is.
const SIDE: u32 = 256;
/// Degrees that a face is seen from the side, and the lens for it: from afar, or a nose gets large.
const TURN: f64 = 24.;
const FOV: f32 = 20.;
/// So far a head turns within its picture, in radians. The eye goes with the rest.
const TURNS: f64 = 0.6;

/// One of them, before it is drawn.
pub struct Second {
    pub name: String,
    pub size: [u32; 2],
    pub eye: Eye,
    pub lit: Lit,
    /// The nodes that are seen in it.
    pub layers: u32,
}

pub fn is_alive(image: &str) -> bool {
    ["face:", "figure:", "camera:"].iter().any(|kind| image.starts_with(kind))
}

/// Whoever stands alone in a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Alone<'a> {
    name: &'a str,
    behind: Option<Color>,
    /// In degrees, to its left.
    turned: f64,
}

/// No name has a `#` in it, but an entity without one is called so, as in `#12`.
fn alone(image: &str) -> Option<Alone<'_>> {
    let name = image.strip_prefix("figure:").or_else(|| image.strip_prefix("face:"))?;
    let (name, behind) = match name.rfind('#').filter(|at| *at > 0) {
        Some(at) => (&name[..at], Some(Color::from_string(&name[at..], Color::BLACK))),
        None => (name, None),
    };
    let turned = name.rsplit_once('@').and_then(|(name, turned)| Some((name, turned.parse::<f64>().ok()?)));
    let (name, turned) = turned.filter(|(_, turned)| turned.is_finite()).unwrap_or((name, 0.));
    Some(Alone { name, behind, turned })
}

/// Everybody who stands alone in one of these, in the order of the pictures. The first gets the second layer.
pub fn figures(all: &[(String, [u32; 2])], world: &World) -> Vec<Entity> {
    let names = all.iter().filter_map(|(image, _)| world.find(alone(image)?.name));
    names.fold(Vec::new(), |mut found, one| {
        if !found.contains(&one) && found.len() < 30 {
            found.push(one);
        }
        found
    })
}
/// The layers that such a picture shows.
pub fn layers(image: &str, world: &World, figures: &[Entity]) -> u32 {
    let one = alone(image).and_then(|own| world.find(own.name));
    one.and_then(|one| figures.iter().position(|other| *other == one)).map_or(u32::MAX, |i| 2 << i)
}

/// Those that a canvas shows, each once, with the size that it asks for.
pub fn asked(canvas: &Canvas) -> Vec<(String, [u32; 2])> {
    let mut all: Vec<(String, [u32; 2])> = Vec::new();
    for command in &canvas.commands {
        let Draw::Image { image, .. } = command else { continue };
        if is_alive(&image.path) && !all.iter().any(|(name, _)| **name == *image.path) {
            let size = if image.size[0].min(image.size[1]) < 16 { [SIDE; 2] } else { image.size.map(|n| n.min(1024)) };
            all.push((image.path.to_string(), size));
        }
    }
    all
}

/// Where it is seen from.
pub fn eye(
    (name, size): (&str, [u32; 2]),
    world: &World,
    places: &Places,
    weight: f64,
    items: &[Item],
    library: &Library,
) -> Result<Eye, Fault> {
    let find = |name: &str| {
        let known = world.entities().filter_map(|entity| world.name(entity));
        world
            .find(name)
            .ok_or_else(|| Fault::new(format!("there is no entity `{name}` for a picture")).fix(closest(name, known)))
    };
    let is_whole = name.starts_with("figure:");
    if let Some(name) = name.strip_prefix("camera:") {
        let entity = find(name)?;
        let lens = world.get::<Camera>(entity).copied();
        let lens = lens.ok_or_else(|| Fault::new(format!("`{name}` is no camera")).fix("give it `camera = {}`"))?;
        return Ok(Eye { place: places.global(world, entity, weight), lens });
    }
    let (name, turned) = alone(name).map_or((name, 0.), |own| (own.name, own.turned));
    let entity = find(name)?;
    let place = places.global(world, entity, weight);
    if is_whole {
        return Ok(whole(place, body(world, entity, items, library), turned, size));
    }
    let [center, size] = face(world, entity, place, items, library);
    let turn = (TURN - turned).to_radians();
    let way = Vec3::new(-real::sin(turn) as f32, 0.06, -real::cos(turn) as f32);
    let distance = f64::from(size.y) * 0.72 / (f64::from(FOV).to_radians() * 0.5).tan();
    let deep = f64::from(size.y);
    let lens = Camera { near: (distance - deep * 0.8) as f32, far: (distance + deep) as f32, ..Camera::fov(FOV) };
    let from = place * (center + way.normalized() * distance);
    Ok(Eye::looking(from, place * center, lens))
}

/// Somebody from head to foot, a little from above.
fn whole(place: Transform3D, body: Aabb, turned: f64, size: [u32; 2]) -> Eye {
    let turn = (TURN * 0.7 - turned).to_radians();
    let way = Vec3::new(-real::sin(turn) as f32, 0.12, -real::cos(turn) as f32).normalized();
    let aspect = f64::from(size[0]) / f64::from(size[1].max(1));
    let (wide, high) = (f64::from(body.size.x.max(body.size.z)) * 1.1, f64::from(body.size.y) * 1.12);
    let distance = high.max(wide / aspect) * 0.5 / (f64::from(FOV).to_radians() * 0.5).tan();
    // What stands far behind needs no place in the depth.
    let around = body.size.length();
    let lens = Camera {
        near: (distance - around).max(distance * 0.1) as f32,
        far: (distance + around) as f32,
        ..Camera::fov(FOV)
    };
    let center = body.get_center();
    Eye::looking(place * (center + way * distance), place * center, lens)
}

/// How large somebody is with a hat, in the space of its entity. It does not change with each step.
fn body(world: &World, entity: Entity, items: &[Item], library: &Library) -> Aabb {
    let skeleton = world.get::<Animator>(entity).and_then(|animator| {
        let figures = library.figures();
        let skeleton = &figures.rig(&animator.model)?.skeleton;
        Some(f64::from(skeleton.rest.place(skeleton, skeleton.find("head")?).origin.y))
    });
    if let Some(head) = skeleton {
        // Heads are large in one style and small in another. What is seen of the mesh tells.
        let mesh = items.iter().find(|item| item.entity == entity).map_or(0., |item| f64::from(item.bounds.end().y));
        let top = ((mesh.clamp(head * 1.15, head * 2.) * 8.).ceil() / 8. + head * 0.12) as f32;
        return Aabb::new(Vec3::new(-top * 0.36, 0., -top * 0.36), Vec3::new(top * 0.72, top, top * 0.72));
    }
    boxes(world, entity, items, world.global(entity)).unwrap_or(Aabb::new(Vec3::new(-0.5, 0., -0.5), Vec3::ONE))
}

/// Around all meshes of an entity and of what belongs to it.
pub fn boxes(world: &World, entity: Entity, items: &[Item], place: Transform3D) -> Option<Aabb> {
    let back = place.affine_inverse();
    let own = items.iter().filter(|item| is_below(world, item.entity, entity));
    own.map(|item| around(back * item.place, item.bounds)).reduce(|a, b| a.merge(b))
}

/// Whether something is this entity, or a part of it.
pub fn is_below(world: &World, mut one: Entity, entity: Entity) -> bool {
    loop {
        match world.parent(one) {
            _ if one == entity => return true,
            Some(parent) => one = parent,
            None => return false,
        }
    }
}

/// The middle and the size of a head, in the space of its entity. It is where it rests, so that who nods does so in
/// the picture.
fn face(world: &World, entity: Entity, place: Transform3D, items: &[Item], library: &Library) -> [Vec3; 2] {
    if let Some(head) = world.get::<Animator>(entity).and_then(|animator| library.head(&animator.model)) {
        return [head.get_center(), Vec3::splat(head.size.x.max(head.size.y).max(head.size.z) * 0.86)];
    }
    let back = place.affine_inverse();
    let own = items.iter().filter(|item| item.entity == entity).map(|item| around(back * item.place, item.bounds));
    let own = own.reduce(|a, b| a.merge(b)).or_else(|| boxes(world, entity, items, place));
    let Some(body) = own else {
        return [Vec3::new(0., 0.5, 0.), Vec3::ONE];
    };
    let (top, height) = (body.end().y, body.size.y.max(0.01));
    let size = (height * 0.45).max(body.size.x.min(body.size.z) * 0.6).min(height);
    let middle = body.get_center();
    [Vec3::new(middle.x, top - size * 0.5, middle.z), Vec3::splat(size)]
}

/// Where a bone is at this moment, and where it rests, in the space of its entity.
pub fn bone(
    name: &str,
    entity: Entity,
    world: &World,
    poses: &Poses,
    weight: f64,
    library: &Library,
) -> Option<[Transform3D; 2]> {
    let animator = world.get::<Animator>(entity)?;
    let figures = library.figures();
    let skeleton = &figures.rig(&animator.model)?.skeleton;
    let bone = skeleton.find(name)?;
    let pose = poses.pose(entity, weight).or_else(|| {
        // Without a window nobody has kept it.
        let mut now = Poses::new();
        now.update(world, &figures);
        now.pose(entity, 1.)
    })?;
    Some([&pose, &skeleton.rest].map(|pose| pose.place(skeleton, bone)))
}

/// A face stays in its picture, also that of somebody who grazes or lies there. Whoever only nods does so in the picture.
pub fn follow(mut eye: Eye, name: &str, world: &World, poses: &Poses, weight: f64, library: &Library) -> Eye {
    let Some(Alone { name, .. }) = alone(name).filter(|_| name.starts_with("face:")) else { return eye };
    let Some(entity) = world.find(name) else { return eye };
    let Some([is, rests]) = bone("head", entity, world, poses, weight, library) else { return eye };
    // A little above the bone, where the face is.
    let place = world.global(entity);
    let up = f64::from(rests.origin.y) * 0.1;
    let point = rests.affine_inverse() * (rests.origin + Vec3::UP * up);
    let middle = place * (rests * point);
    let turned = place.basis * is.basis * (place.basis * rests.basis).inverse();
    let (axis, angle) = angle(turned.orthonormalized().get_rotation_quaternion());
    if angle > TURNS {
        let turn = Basis::from_axis_angle(axis, angle - TURNS);
        eye.place = Transform3D::new(turn * eye.place.basis, middle + turn * (eye.place.origin - middle));
    }
    let way = place * (is * point) - middle;
    let free = (eye.place.origin - middle).length() * (f64::from(FOV).to_radians() * 0.5).tan() * 0.1;
    let far = way.length();
    if far > free {
        eye.place.origin += way * ((far - free) / far);
    }
    eye
}
/// The shorter way around.
fn angle(turn: Quat) -> (Vec3, f64) {
    let (axis, angle) = (turn.get_axis(), turn.get_angle());
    if angle > std::f64::consts::PI { (-axis, std::f64::consts::TAU - angle) } else { (axis, angle) }
}

/// The light for one alone is that of a photographer: always the same, from the front, so that it can be read at night
/// too.
pub fn light(name: &str, eye: &Eye, lit: &Lit, weather: &Weather) -> Lit {
    let Some(Alone { behind, .. }) = alone(name) else { return lit.clone() };
    let sun = eye.place.basis * Vec3::new(-0.55, 0.62, 0.9).normalized();
    let behind = behind.unwrap_or(Color::rgb(0.2, 0.22, 0.27));
    Lit { environment: weather.studio(sun, behind), contact: [0.; 2] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::Mesh;
    use agentengine_world::Transform;

    #[test]
    fn a_face_that_bows_far_stays_in_the_picture() {
        let library = Library::new(std::env::temp_dir().join("no such folder"));
        let mut world = World::new();
        let one = world.spawn("one");
        world.with(one, Transform::at(Vec3::new(3., 0., 0.))).with(one, Animator::playing("mannequin", "idle"));
        let eye = Eye { place: Transform3D::IDENTITY.translated(Vec3::new(3., 1.6, -2.)), lens: Camera::fov(FOV) };
        let mut seen = |down: f32| {
            let goal = world.get_mut::<Animator>(one).unwrap().look_at("spine", Vec3::new(3., 1. - down, -1.));
            goal.fade = 0.;
            crate::figures::animate(&mut world, &library);
            follow(eye, "face:one#102030", &world, &Poses::new(), 1., &library).place.origin - eye.place.origin
        };
        assert!(seen(0.).length() < 0.03);
        let way = seen(20.);
        assert!(way.y() < -0.1, "it goes down with the head: {way:?}");
    }

    /// A post of two metres that looks to +X, as no other direction is right by chance.
    #[test]
    fn a_face_is_seen_from_its_front_and_a_camera_as_it_stands() {
        let mut world = World::new();
        let post = world.spawn("post");
        let place = Transform::at(Vec3::new(4., 1., 0.)).look_at(Vec3::new(9., 1., 0.));
        world.with(post, place).with(post, Mesh::Box { size: Vec3::new(0.5, 2., 0.5) });
        let mirror = world.spawn("mirror");
        world.with(mirror, Transform::at(Vec3::UP)).with(mirror, Camera::fov(33.));
        let bounds = Aabb::new(Vec3::new(-0.25, -1., -0.25), Vec3::new(0.5, 2., 0.5));
        let items = [Item { entity: post, place: world.global(post), bounds, flat: false }];
        let (places, library) = (Places::default(), Library::new(std::env::temp_dir().join("no such folder")));
        let eye = |name: &str| eye((name, [256, 512]), &world, &places, 1., &items, &library);
        let seen = eye("face:post").unwrap();
        let at = seen.place.origin;
        assert!(at.x() > 5. && at.z().abs() < at.x() - 4. && at.y() > 1.4, "{at:?}");
        let ahead = -seen.place.basis.z().normalized();
        assert!(ahead.x() < -0.8, "it looks at the face: {ahead:?}");
        assert_eq!(eye("camera:mirror").unwrap().lens.fov, 33.);
        // The whole of it, from farther away, and nothing behind it.
        let whole = eye("figure:post#2b2118").unwrap();
        let far = (whole.place.origin - Vec3::new(4., 1., 0.)).length();
        assert!(far > 5. && f64::from(whole.lens.far) < far + 3. && whole.place.origin.x() > 8., "{whole:?}");
        assert_eq!(eye("face:post#ff0000").unwrap().place, seen.place);
        // Its left side: the light and the eye go around it to the other side.
        let turned = eye("figure:post@90#2b2118").unwrap();
        let [ahead, aside] = [&whole, &turned].map(|eye| eye.place.origin - Vec3::new(4., 1., 0.));
        assert!((ahead.length() - aside.length()).abs() < 1e-3 && ahead.normalized().dot(aside.normalized()) < 0.1);
        let alone = |name| alone(name).map(|own| (own.name, own.behind, own.turned));
        assert_eq!(alone("figure:post#2b2118"), Some(("post", Some(Color::hex(0x2b2118ff)), 0.)));
        assert_eq!(alone("figure:post@-40#2b2118"), Some(("post", Some(Color::hex(0x2b2118ff)), -40.)));
        assert_eq!(alone("face:#12#ff0000"), Some(("#12", Some(Color::rgb(1., 0., 0.)), 0.)));
        assert_eq!(alone("face:#12"), Some(("#12", None, 0.)));
        assert_eq!(alone("face:a@b"), Some(("a@b", None, 0.)));
        let asked = ["camera:mirror", "face:post", "figure:post#2b2118"].map(|name| (name.to_owned(), [256; 2]));
        let figures = figures(&asked, &world);
        assert_eq!(figures, [post]);
        assert_eq!(asked.each_ref().map(|(name, _)| layers(name, &world, &figures)), [u32::MAX, 2, 2]);
        assert!(eye("face:pots").unwrap_err().fix.contains("`post`"));
        assert!(eye("camera:post").unwrap_err().fix.contains("camera"));
    }
}
