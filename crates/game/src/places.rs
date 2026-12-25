//! Where entities are between two ticks.
use agentengine_core::Transform3D;
use agentengine_world::{Entity, Transform, Transform2, World};
use std::cell::Cell;

/// The transforms of the tick before. Pictures of a window are drawn between two ticks, so that motion is
/// smooth on a screen of any speed. Without them everything is where the last tick has put it.
#[derive(Default)]
pub struct Places {
    space: Vec<Option<(Entity, Transform)>>,
    flat: Vec<Option<(Entity, Transform2)>>,
    /// The camera that follows somebody, where it is in the picture that is made now. It knows more of the mouse than
    /// the ticks, and what hangs on it moves with it.
    pub camera: Cell<Option<(Entity, Transform3D)>>,
}

fn fill<T: Copy>(list: &mut Vec<Option<(Entity, T)>>, all: impl Iterator<Item = (Entity, T)>) {
    list.clear();
    for (entity, item) in all {
        // They come by index.
        list.resize(entity.index(), None);
        list.push(Some((entity, item)));
    }
}

impl Places {
    /// Before a tick.
    pub fn keep(&mut self, world: Option<&World>) {
        if let Some(world) = world {
            fill(&mut self.space, world.all::<Transform>().map(|(entity, t)| (entity, *t)));
            fill(&mut self.flat, world.all::<Transform2>().map(|(entity, t)| (entity, *t)));
        }
    }
    /// These did not move there but were put there.
    pub fn cut(&mut self, entities: &[Entity]) {
        for entity in entities {
            if let Some(one) = self.space.get_mut(entity.index()) {
                *one = None;
            }
            if let Some(one) = self.flat.get_mut(entity.index()) {
                *one = None;
            }
        }
    }
    pub fn forget(&mut self) {
        self.space.clear();
        self.flat.clear();
    }

    fn before<T: Copy + PartialEq>(list: &[Option<(Entity, T)>], entity: Entity) -> Option<T> {
        let (own, before) = (*list.get(entity.index())?)?;
        (own == entity).then_some(before)
    }

    /// Relative to the parent. `weight` goes from the tick before, 0, to the present one, 1.
    pub fn local(&self, world: &World, entity: Entity, weight: f64) -> Transform {
        let now = world.get::<Transform>(entity).copied().unwrap_or_default();
        match Self::before(&self.space, entity) {
            Some(before) if weight < 1. && before != now => before.between(&now, weight),
            _ => now,
        }
    }
    pub fn flat(&self, world: &World, entity: Entity, weight: f64) -> Transform2 {
        let now = world.get::<Transform2>(entity).copied().unwrap_or_default();
        match Self::before(&self.flat, entity) {
            Some(before) if weight < 1. && before != now => before.between(&now, weight),
            _ => now,
        }
    }
    pub fn global(&self, world: &World, entity: Entity, weight: f64) -> Transform3D {
        let camera = self.camera.get();
        let moved = |entity: Entity| camera.filter(|(own, _)| *own == entity).map(|(_, place)| place);
        if let Some(place) = moved(entity) {
            return place;
        }
        let mut place = self.local(world, entity, weight).matrix();
        let mut above = world.parent(entity);
        while let Some(parent) = above {
            if let Some(above) = moved(parent) {
                return above * place;
            }
            place = self.local(world, parent, weight).matrix() * place;
            above = world.parent(parent);
        }
        place
    }
}

#[test]
fn entities_are_drawn_between_two_ticks_unless_they_were_put_somewhere() {
    use agentengine_core::Vec3;
    let mut world = World::new();
    let (arm, hand) = (world.spawn("arm"), world.spawn("hand"));
    world.with(arm, Transform::at(Vec3::ZERO)).with(hand, Transform::at(Vec3::UP));
    world.attach(hand, Some(arm)).unwrap();
    let mut places = Places::default();
    places.keep(Some(&world));
    world.get_mut::<Transform>(arm).unwrap().position = Vec3::new(4., 0., 0.);
    assert_eq!(places.global(&world, hand, 0.5).origin, Vec3::new(2., 1., 0.));
    assert_eq!(places.global(&world, hand, 1.).origin, Vec3::new(4., 1., 0.));
    places.cut(&[arm]);
    assert_eq!(places.global(&world, hand, 0.5).origin, Vec3::new(4., 1., 0.));
    // Another entity in the same place does not fly in from there.
    places.keep(Some(&world));
    world.despawn(arm);
    let new = world.spawn("new");
    world.with(new, Transform::at(Vec3::UP));
    assert_eq!((new.index(), places.global(&world, new, 0.).origin), (0, Vec3::UP));
}
