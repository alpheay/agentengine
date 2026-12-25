//! A meadow on which animals wander about and stop to eat. The animals themselves have no code.
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub navigation: Navigation,
}

impl Game for Demo {
    const NAME: &str = "meadow";
    type Command = ();

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let world = start.load("character/fox-meadow")?;
        Ok(Self { world, physics: Physics::new(), navigation: Navigation::default() })
    }

    fn step(&mut self, step: &mut Step<()>) {
        for one in self.world.having::<(&Walker, &Animator)>() {
            let mut random = Random::new(step.tick.0 * 977 + one.to_bits());
            let goal = random.direction2() * random.range(0., 10.);
            match random.whole(0, 600) {
                0 => self.world.get_mut::<Walker>(one).unwrap().go(Vec3::new(goal.x, 0., goal.y)),
                1 => {
                    self.world.get_mut::<Walker>(one).unwrap().stop();
                    self.world.get_mut::<Animator>(one).unwrap().play("eat", 0.4);
                }
                _ => {}
            }
        }
        step.navigate(&mut self.world, &mut self.navigation, &mut self.physics);
        step.physics(&mut self.world, &mut self.physics);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

#[test]
fn they_walk_eat_and_stay_on_the_meadow() -> Result<()> {
    let mut play = Play::<Demo>::new(3)?;
    let all = play.game().world.clone().having::<(&Walker, &Animator)>();
    let at = |play: &Play<Demo>| -> Vec<Vec3> { all.iter().map(|one| play.game().world.global(*one).origin).collect() };
    let first = at(&play);
    let mut states = std::collections::BTreeSet::new();
    for _ in 0..120 {
        play.step(10);
        let world = &play.game().world;
        states.extend(all.iter().map(|one| world.get::<Animator>(*one).unwrap().state.clone()));
    }
    let last = at(&play);
    let walked = first.iter().zip(&last).filter(|(a, b)| (**a - **b).length() > 1.).count();
    assert!(walked * 2 > all.len(), "{walked} of {} have gone somewhere", all.len());
    assert!(last.iter().all(|at| at.x.abs() < 14. && at.z.abs() < 14.), "{last:?}");
    assert!(["ground", "eat"].iter().all(|state| states.contains(*state)), "{states:?}");
    play.check()
}

/// Their colliders are as long as they are. An upright one lets the head through.
#[test]
fn no_head_goes_through_a_wall() -> Result<()> {
    let mut play = Play::<Demo>::new(3)?;
    let world = &mut play.game_mut().world;
    let wall = world.spawn("wall");
    world.insert(wall, Transform::at(Vec3::new(0., 1., -10.)));
    world.insert(wall, Collider::cuboid(Vec3::new(40., 6., 1.)));
    // From the middle of each to its nose.
    let noses =
        [("fox", 0.55), ("wolf", 0.88), ("husky", 0.72), ("deer", 1.08), ("stag", 1.38), ("horse", 1.6), ("cow", 1.7)];
    for (at, (name, _)) in noses.into_iter().enumerate() {
        let one = world.find(name).expect("it is on the meadow");
        world.remove::<Walker>(one);
        let place = world.get_mut::<Transform>(one).unwrap();
        (place.position, place.rotation) = (Vec3::new(at as f32 * 3. - 9., 0.3, -6.), Quat::IDENTITY);
        world.get_mut::<Character>(one).unwrap().walk = Vec3::new(0., 0., -2.);
    }
    play.step(240);
    for (name, nose) in noses {
        let far = play.game().world.global(play.game().world.find(name).unwrap()).origin.z() + 9.5;
        assert!((nose * 0.9..nose + 0.2).contains(&far), "{name} is {far} m from the wall");
    }
    play.check()
}
