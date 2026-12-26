//! What a [`Camera`](crate::Camera) is sharp at: `focus` and `aperture`.
use crate::Camera;
use crate::places::Places;
use crate::portrait::boxes;
use crate::stage::{Item, belongs};
use crate::view::Eye;
use agentengine_core::{Fault, Result, Vec3};
use agentengine_reflect::{Reader, Reflect, Shape, Shapes, StateHash, Value};
use agentengine_world::{Entity, World};

/// What a [`Camera`] is sharp at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Focus {
    /// So many metres along the view.
    At(f32),
    /// Somebody, wherever they go.
    On(Entity),
}

/// A number, or the name of an entity.
impl Reflect for Focus {
    fn to_value(&self) -> Value {
        match self {
            Self::At(metres) => metres.to_value(),
            Self::On(entity) => entity.to_value(),
        }
    }
    fn to_save(&self) -> Value {
        self.to_value()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        match self {
            Self::At(metres) => metres.hash_state(hash),
            Self::On(entity) => entity.hash_state(hash),
        }
    }
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
        if let Some(key) = path.first() {
            return reader.problem(format!("there is no `{key}` in a focus"), "end the path before it");
        }
        if let Some(new) = Self::from_value(value, reader) {
            *self = new;
        }
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        if value.is_string() {
            return Entity::from_value(value, reader).map(Self::On);
        }
        let Some(metres) = value.as_f64().map(|metres| metres as f32).filter(|metres| metres.is_finite()) else {
            reader.expected("metres such as 3.5, or the name of an entity", value);
            return None;
        };
        Some(Self::At(metres))
    }
    fn copy_state(&self, _: &mut Reader) -> Option<Self> {
        Some(*self)
    }
    fn describe(shapes: &mut Shapes) -> Shape {
        Shape::Either(vec![Shape::Number, Entity::describe(shapes)])
    }
}

/// What this camera says without a use.
pub fn idle(lens: &Camera) -> Option<Fault> {
    (lens.focus.is_none() && lens.aperture != Camera::default().aperture).then(|| {
        Fault::new("warning: `aperture` of the `Camera` does nothing without a `focus`")
            .fix("write `focus = \"player\"`, or a distance in metres, beside it")
    })
}

/// The lens of this eye for the renderer, if it blurs anything. It depends on this state alone, so a cut to somebody
/// else is one. `unseen` is whom the rig does not draw now, see `Stage::unseen`.
pub(crate) fn of(
    eye: &Eye,
    world: &World,
    places: &Places,
    weight: f64,
    items: &[Item],
    unseen: Option<[Entity; 2]>,
) -> Result<Option<agentengine_render::Focus>> {
    let Camera { focus: Some(focus), aperture, ortho, near, .. } = eye.lens else { return Ok(None) };
    if ortho.is_some() {
        return Err(Fault::new("a camera with `ortho` is sharp everywhere, and its `focus` does nothing")
            .fix("leave out one of the two"));
    }
    let distance = match focus {
        Focus::At(metres) => metres.max(near),
        Focus::On(entity) if world.contains(entity) => {
            match middle(eye, entity, world, places, weight, items, unseen).filter(|distance| *distance > near) {
                Some(distance) => distance,
                None => return Ok(None),
            }
        }
        Focus::On(entity) => {
            return Err(Fault::new(format!("the camera has its `focus` on `{entity}`, which is gone"))
                .fix("set it to somebody who is there, to metres or to null"));
        }
    };
    let opening = eye.lens.millimetres() / 1000. / aperture.max(0.01);
    Ok(Some(agentengine_render::Focus { distance, opening, part: 1. }))
}

/// How far away the middle of somebody is as one sees it. Their middle itself is inside of them, so it is where the way
/// there enters a ball that fills the box around them. `None` within that ball, and for whom the rig does not draw.
fn middle(
    eye: &Eye,
    entity: Entity,
    world: &World,
    places: &Places,
    weight: f64,
    items: &[Item],
    unseen: Option<[Entity; 2]>,
) -> Option<f32> {
    let place = places.global(world, entity, weight);
    let body = boxes(world, entity, items, place);
    // Something without a body that hangs on them, such as a mark for where they aim, was never seen and still counts.
    let is_unseen = |ends: [Entity; 2]| belongs(world, entity, ends) && (body.is_some() || entity == ends[0]);
    if unseen.is_some_and(is_unseen) {
        return None;
    }
    let Some(body) = body else { return Some(-eye.local(place.origin).z) };
    let half = (body.size * 0.5).max(Vec3::splat(1e-3));
    let from = (place.affine_inverse() * eye.place.origin - body.get_center()) / half;
    let away = from.length();
    let at = eye.place.origin.lerp(place * body.get_center(), 1. - 1. / away);
    (away > 1.).then(|| -eye.local(at).z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Host;
    use crate::picture::Shot;
    use crate::prelude::*;
    use crate::session::Session;

    /// A scene that nobody plays.
    #[derive(Clone, Reflect)]
    struct Set {
        world: World,
    }
    impl Game for Set {
        const NAME: &str = "set";
        type Command = ();
        fn new(start: &mut Start) -> Result<Self> {
            Ok(Self { world: start.load("main")? })
        }
        fn step(&mut self, _: &mut Step<()>) {}
        fn world(&self) -> Option<&World> {
            Some(&self.world)
        }
        fn world_mut(&mut self) -> Option<&mut World> {
            Some(&mut self.world)
        }
    }

    const POSTS: &str = r##"
[entities.near]
at = [0, 1, -3]
mesh.box.size = [0.5, 2, 1]
[entities.far]
at = [2, 1, -9]
mesh.ball.radius = 1
[entities.hat]
parent = "near"
at = [0, 1.2, 0]
mesh.ball.radius = 0.2
[entities.aim]
parent = "near"
at = [0, 0, -4]
[entities.empty]
at = [0, 1, -5]
[entities.behind]
at = [0, 1, 4]
mesh.ball.radius = 1
[entities.beside]
at = [3, 1, 0]
[entities.around]
at = [0, 1, -1]
mesh.ball.radius = 2
[entities.camera]
at = [0, 1, 0]
"##;
    fn load(camera: &str) -> Result<Host<Set>> {
        follow(camera, "")
    }
    /// With more for the entity of the camera.
    fn follow(camera: &str, more: &str) -> Result<Host<Set>> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("assets/scenes");
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("main.toml"), format!("{POSTS}camera = {{ {camera} }}\n{more}\n")).unwrap();
        let mut session = Session::new(1, None, folder.path().into())?;
        session.loud = true;
        Ok(Host::new(session))
    }
    /// What the renderer gets, and what is told.
    fn seen(host: &mut Host<Set>) -> (Option<agentengine_render::Focus>, Vec<String>) {
        let all = host.compose(&Shot::new([320, 180])).unwrap();
        (all.lit.unwrap().environment.focus, all.faults.iter().map(Fault::to_string).collect())
    }

    #[test]
    fn metres_or_a_name_say_what_is_sharp() {
        for (focus, distance) in [("3.5", 3.5), ("\"near\"", 2.5), ("\"far\"", 8.024), ("\"empty\"", 5.)] {
            let mut host = load(&format!("lens = 50, aperture = 2, focus = {focus}")).unwrap();
            let (seen, faults) = seen(&mut host);
            let seen = seen.unwrap();
            assert!(faults.is_empty(), "{faults:?}");
            assert!((seen.distance - distance).abs() < 0.03, "{focus}: {seen:?}");
            assert!((seen.opening - 0.025).abs() < 1e-5, "{seen:?}");
        }
        assert_eq!(seen(&mut load("lens = 50").unwrap()).0, None);
    }

    /// There is nothing to be sharp at, and a blur of all would tell nobody why.
    #[test]
    fn who_is_not_in_front_blurs_nothing() {
        for name in ["behind", "beside", "around"] {
            let mut host = load(&format!("focus = \"{name}\"")).unwrap();
            assert_eq!(seen(&mut host), (None, vec![]), "{name}");
        }
        // A rig does not draw whom it is too near to, nor what they wear.
        let rigs = [("kind = \"eyes\", pitch = -70", false), ("distance = 0.6", false), ("distance = 3", true)];
        for (rig, is_seen) in rigs {
            // Nobody has ever seen the mark for where they aim.
            for (name, is_seen) in [("near", is_seen), ("hat", is_seen), ("aim", true)] {
                let rig = format!("rig = {{ target = \"near\", {rig} }}");
                let (focus, faults) = seen(&mut follow(&format!("focus = \"{name}\""), &rig).unwrap());
                assert!(focus.is_some() == is_seen && faults.is_empty(), "{name}, {rig}: {focus:?} {faults:?}");
            }
        }
    }

    /// A game says it with a line, and the next picture has it.
    #[test]
    fn the_focus_goes_to_somebody_else_at_once() {
        let mut host = load("focus = \"near\"").unwrap();
        let world = &mut host.session.state.game.world;
        let [camera, near, far] = ["camera", "near", "far"].map(|name| world.find(name).unwrap());
        world.get_mut::<Camera>(camera).unwrap().focus = Some(Focus::On(far));
        assert!(seen(&mut host).0.unwrap().distance > 8.);
        let world = &mut host.session.state.game.world;
        world.get_mut::<Camera>(camera).unwrap().focus = Some(Focus::On(near));
        world.despawn(near);
        let (focus, faults) = seen(&mut host);
        assert_eq!(focus, None);
        assert!(faults.iter().any(|fault| fault.contains("which is gone")), "{faults:?}");
        host.session.state.game.world.with(camera, Camera { focus: Some(Focus::At(3.)), ..Camera::ortho(4.) });
        let (focus, faults) = seen(&mut host);
        assert!(focus.is_none() && faults.iter().any(|fault| fault.contains("`ortho`")), "{faults:?}");
    }

    #[test]
    fn a_wrong_focus_is_told_with_the_closest_name() {
        for (focus, told) in
            [("\"neer\"", "`near`"), ("0", "0.01"), ("true", "metres such as 3.5"), ("[1, 2]", "the name of an entity")]
        {
            let fault = load(&format!("focus = {focus}")).err().unwrap_or_else(|| panic!("{focus} is taken"));
            let fault = fault.to_string();
            assert!(fault.contains(told) && fault.contains("focus"), "{focus}: {fault}");
        }
    }

    #[test]
    fn it_is_described_as_a_number_or_a_name() {
        let mut shapes = Shapes::default();
        let camera = Camera::describe(&mut shapes);
        assert!(shapes.text().contains("    focus: number or Entity or null (at least 0.01)\n"), "{}", shapes.text());
        let schema = shapes.json_schema(&camera);
        let kinds = &schema["$defs"]["Camera"]["properties"]["focus"]["anyOf"][0]["anyOf"];
        assert!(kinds[0]["type"] == "number" && kinds[1]["type"] == "string", "{schema}");
    }

    /// Those who have none are saved and counted as before there was one.
    #[test]
    fn it_is_read_back_and_nobody_else_changes() {
        let mut world = World::new();
        let somebody = world.spawn("somebody");
        for focus in [Focus::At(3.5), Focus::On(somebody)] {
            let mut reader = Reader::strict();
            assert_eq!(Focus::from_value(&focus.to_value(), &mut reader), Some(focus));
        }
        let hash = |camera: Camera| {
            let mut hash = StateHash::new();
            camera.hash_state(&mut hash);
            hash.finish()
        };
        let [none, at, on] = [None, Some(Focus::At(3.5)), Some(Focus::On(somebody))]
            .map(|focus| hash(Camera { focus, ..Camera::default() }));
        assert!(none == hash(Camera::default()) && none != at && at != on && none != on);
    }
}
