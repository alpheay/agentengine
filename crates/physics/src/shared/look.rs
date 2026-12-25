//! How agents see the physics, and how it is saved.
use super::dim::*;
use super::events::{Event, Touch};
use super::overlay::Show;
use super::physics::{Link, Physics, State};
use crate::codec;
use crate::common::{BodyKind, Problem};
use agentengine_core::{Color, Vec3};
use agentengine_reflect::{
    Kind, Part, Reader, Reflect, Shape, Shapes, StateHash, Value, Wall, json, lend, lent, whole,
};
use agentengine_world::Entity;
use std::collections::BTreeMap;

/// What the packed state is made for. Another version of Rapier has another state.
const FORMAT: &str = "1, rapier 0.36.1";
const FIELDS: [&str; 4] = ["gravity", "unit", "iterations", "state"];
/// The first one is long, so it is only there for those who ask for it.
const VIEWS: [&str; 6] = ["bodies", "counts", "layers", "contacts", "events", "problems"];

/// How much there is of everything.
#[derive(Reflect)]
struct Counts {
    colliders: usize,
    bodies: usize,
    moving: usize,
    asleep: usize,
    characters: usize,
    joints: usize,
    contacts: usize,
}

/// A [`Touch`] with names, because agents do not know an entity by its number.
#[derive(Reflect)]
struct Contact {
    a: String,
    b: String,
    sensor: bool,
    point: Point,
    normal: Point,
    depth: f32,
    impulse: f32,
}

/// An [`Event`] with names.
#[derive(Reflect)]
enum Told {
    Enter(Contact),
    Leave { a: String, b: String },
    Broke { joint: String },
}

/// One entity, as the physics has it.
#[derive(Reflect)]
struct Seen {
    kind: String,
    asleep: Option<bool>,
    mass: Option<f32>,
    joint_position: Option<f32>,
    joint_force: Option<f32>,
    /// It is `a` in all of them.
    touching: Vec<Contact>,
    problems: Vec<Problem>,
}

impl Physics {
    fn name(&self, entity: Entity) -> String {
        self.link(entity).map_or_else(|| entity.to_string(), |link| link.name.clone())
    }
    fn named(&self, touch: &Touch) -> Contact {
        let Touch { a, b, sensor, point, normal, depth, impulse } = *touch;
        Contact { a: self.name(a), b: self.name(b), sensor, point, normal, depth, impulse }
    }
    fn told(&self, event: &Event) -> Told {
        match event {
            Event::Enter(touch) => Told::Enter(self.named(touch)),
            Event::Leave(touch) => Told::Leave { a: self.name(touch.a), b: self.name(touch.b) },
            Event::Broke { joint } => Told::Broke { joint: self.name(*joint) },
        }
    }

    fn counts(&self) -> Counts {
        let links = || self.state.links.iter().flatten();
        let dynamic = || links().filter(|link| link.body.as_ref().is_some_and(|body| body.kind == BodyKind::Dynamic));
        let asleep = dynamic().filter(|link| self.is_asleep(Entity::from_bits(link.entity))).count();
        Counts {
            colliders: self.state.colliders.len(),
            bodies: links().filter(|link| link.body.is_some()).count(),
            moving: dynamic().count() - asleep,
            asleep,
            characters: links().filter(|link| link.walks).count(),
            joints: links().filter(|link| link.held().is_some()).count(),
            contacts: self.state.touching.len(),
        }
    }

    fn show(&self, link: &Link) -> Seen {
        let entity = Entity::from_bits(link.entity);
        let kind = match (link.walks, &link.body) {
            (true, _) => "character",
            (_, Some(body)) => match body.kind {
                BodyKind::Dynamic => "dynamic",
                BodyKind::Kinematic => "kinematic",
                BodyKind::Fixed => "fixed",
            },
            _ if link.collider.is_some() => "scenery",
            _ => "joint",
        };
        let rigid = self.rigid(entity).filter(|rigid| rigid.is_dynamic());
        Seen {
            kind: kind.into(),
            asleep: rigid.map(RigidBody::is_sleeping),
            mass: rigid.map(RigidBody::mass),
            joint_position: self.joint_at(link),
            joint_force: self.joint_force(entity),
            touching: self.touching(entity).iter().map(|touch| self.named(touch)).collect(),
            problems: link.problems.clone(),
        }
    }

    /// What only shows how things are.
    fn view(&self, key: &str, visit: &mut dyn FnMut(&dyn Reflect)) -> bool {
        match key {
            "counts" => visit(&self.counts()),
            "layers" => visit(&self.state.layers.names),
            "contacts" => visit(&self.contacts().iter().map(|touch| self.named(touch)).collect::<Vec<_>>()),
            "events" => visit(&self.events().iter().map(|event| self.told(event)).collect::<Vec<_>>()),
            "problems" => visit(&self.problems()),
            "bodies" => {
                let links = self.state.links.iter().flatten();
                visit(&links.map(|link| (link.name.clone(), self.show(link))).collect::<BTreeMap<_, _>>());
            }
            _ => return false,
        }
        true
    }

    fn restore(&mut self, value: &Value, reader: &mut Reader) {
        let again =
            "the bodies start again from their components: joints from where they are now, and nothing touches yet";
        let old = value.get("format").and_then(Value::as_str) != Some(FORMAT);
        let read = || {
            let bytes = codec::unpack(value.get("data")?.as_str()?)?;
            let sum = value.get("sum")?.as_str()?;
            (sum == checksum(&bytes)).then(|| codec::decode::<State>(&bytes).ok()).flatten()
        };
        let state = if old { None } else { read() };
        if state.is_none() {
            let why = if old { "was saved by another version" } else { "is damaged" };
            reader.note(format!("the state of the physics {why}, so {again}"));
        }
        *self.state = state.unwrap_or_default();
        self.colliders_seen = None;
    }
}

fn checksum(bytes: &[u8]) -> String {
    let mut hash = StateHash::new();
    hash.bytes(bytes);
    format!("{:016x}", hash.finish())
}

/// To agents it shows its settings, `counts`, `layers`, `contacts`, `events` and `problems`. The path
/// `physics/bodies/<entity>` tells how the physics sees one entity.
impl Reflect for Physics {
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn part_kind(&self) -> Kind {
        Kind::Object
    }
    fn to_value(&self) -> Value {
        whole(self, false)
    }
    fn to_save(&self) -> Value {
        // The clone shares the shapes.
        if let Some(value) = lend(self) {
            return value;
        }
        let bytes = codec::encode(&*self.state);
        let state = json!({ "format": FORMAT, "sum": checksum(&bytes), "data": codec::pack(&bytes) });
        json!({
            "gravity": self.gravity.to_save(),
            "unit": self.unit.to_save(),
            "iterations": self.iterations,
            "state": state,
        })
    }
    fn hash_state(&self, hash: &mut StateHash) {
        self.gravity.hash_state(hash);
        self.unit.hash_state(hash);
        self.iterations.hash_state(hash);
        codec::hash(&*self.state, hash);
    }
    fn each_part(&self, visit: &mut dyn FnMut(Part<'_>)) {
        let mut part = |key, item: &dyn Reflect, saved| visit(Part { key, item, saved });
        part("gravity", &self.gravity, true);
        part("unit", &self.unit, true);
        part("iterations", &self.iterations, true);
        for key in &VIEWS[1..] {
            self.view(key, &mut |item| part(key, item, false));
        }
    }
    fn with_part(&self, key: &str, visit: &mut dyn FnMut(&dyn Reflect)) -> bool {
        match key {
            "gravity" => visit(&self.gravity),
            "unit" => visit(&self.unit),
            "iterations" => visit(&self.iterations),
            _ => return self.view(key, visit),
        }
        true
    }
    fn overlay_lines(&self, overlay: &str, draw: &mut dyn FnMut(Vec3, Vec3, Color)) {
        if overlay == "physics" {
            for line in self.overlay(&Show::default()) {
                draw(in_space(line.from), in_space(line.to), line.color);
            }
        }
    }
    fn wall_between(&self, from: Vec3, to: Vec3, flat: bool) -> Option<Wall> {
        if flat == FLAT { self.wall(from_space(from), from_space(to)) } else { None }
    }
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
        reader.fields(NAME, &FIELDS, false, path, value, &mut |key, rest, value, reader| {
            reader.within(key, |reader| match key {
                "gravity" => self.gravity.set_at(rest, value, reader),
                "unit" => {
                    self.unit.set_at(rest, value, reader);
                    reader.range(&self.unit, Some(1e-3), Some(1e6));
                }
                "iterations" => self.iterations.set_at(rest, value, reader),
                "state" => self.restore(value, reader),
                key if VIEWS.contains(&key) => {
                    let fix =
                        "change the components in the world instead; only gravity, unit and iterations can be set";
                    reader.problem("this only shows how things are", fix);
                }
                _ => {}
            });
            FIELDS.contains(&key) || VIEWS.contains(&key)
        });
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        if let Some(physics) = lent(value) {
            return Some(physics);
        }
        let map = reader.map(NAME, &FIELDS, false, value)?;
        let mut new = Self::new();
        new.unit = reader.field(&map, "unit", &[], || Some(new.unit))?;
        let gravity = Self::with_unit(new.unit).gravity;
        new.gravity = reader.field(&map, "gravity", &[], || Some(gravity))?;
        new.iterations = reader.field(&map, "iterations", &[], || Some(new.iterations))?;
        if let Some(state) = map.get("state") {
            reader.within("state", |reader| new.restore(state, reader));
        }
        Some(new)
    }
    /// A scene does not have to mention the physics.
    fn when_absent(_: bool) -> Option<Self> {
        Some(Self::new())
    }
    fn describe(shapes: &mut Shapes) -> Shape {
        settings(shapes)
    }
}

/// What can be written about the physics.
fn settings(shapes: &mut Shapes) -> Shape {
    #[derive(Reflect)]
    #[allow(dead_code)]
    struct Physics {
        #[reflect(default)]
        gravity: Point,
        #[reflect(default)]
        unit: f32,
        #[reflect(default)]
        iterations: u32,
    }
    <Physics as Reflect>::describe(shapes)
}
