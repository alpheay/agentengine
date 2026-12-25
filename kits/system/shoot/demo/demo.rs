//! The yard of a fort with eight weapons against skeletons, from a pistol to magic.
use crate::kit::fight::{self, Fighter, Rival};
#[cfg(test)]
use crate::kit::health::Outcome;
use crate::kit::health::{self, Health, Hit, Voice};
use crate::kit::shoot::{self, Gun, Mode, Wish};
#[cfg(test)]
use crate::kit::shoot::{Blast, Shot};
use crate::kit::{hit, moves, numbers};
#[cfg(test)]
use agentengine_game::physics::{Body, Collider, Shape};
use agentengine_game::physics::{Character, Filter, Physics};
use agentengine_game::prelude::*;
use agentengine_game::{Gaze, Hidden, Sounds, Surface, View};

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    /// The weapon in the hand, from 0.
    pub weapon: usize,
    /// It plays by itself, some seconds with each weapon.
    pub watch: bool,
    /// What came of the shots, newest last.
    pub hits: Vec<Hit>,
    pub fallen: u32,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// Metres per second.
    Walk(Vec3),
    Look(Gaze),
    Shoot(Wish),
    /// The weapon with this number, from 0.
    Take(usize),
    Watch,
    /// From the beginning.
    Again,
}

/// Each is a prefab of `weapon/arsenal`.
const WEAPONS: [&str; 8] = ["pistol", "rifle", "shotgun", "sniper", "bow", "launcher", "crystal-staff", "skull-staff"];

/// Where skeletons come out of the ground.
const PLACES: [[f32; 2]; 5] = [[15., -20.5], [10., -18.], [20.5, -17.], [7., -14.], [23., -21.]];

impl Game for Demo {
    const NAME: &str = "shoot";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.title = "The yard".into();
        let keys = &mut settings.bindings;
        keys.axis("side", ["a/d", "pad left x"]).axis("ahead", ["s/w", "pad left y"]);
        keys.axis("turn", ["left/right", "pad right x"]).axis("tilt", ["down/up", "pad right y"]);
        for (at, name) in WEAPONS.iter().enumerate() {
            keys.action(name, [(at + 1).to_string().as_str()]);
        }
        keys.action("next", ["tab", "pad north"]).action("again", ["enter", "pad start"]);
        Wish::keys(keys);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let world = start.load("system/shoot")?;
        Ok(Self { world, physics: Physics::default(), weapon: 0, watch: false, hits: Vec::new(), fallen: 0 })
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if input.pressed("again") {
            send.push(Command::Again);
        }
        if self.watch {
            return;
        }
        let way = View::of(&self.world).along(input.vector("side", "ahead"));
        send.push(Command::Walk(way * 3.6));
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        send.extend(Wish::read(&self.world, input).map(Command::Shoot));
        send.extend(WEAPONS.iter().position(|name| input.pressed(name)).map(Command::Take));
        if input.pressed("next") {
            send.push(Command::Take((self.weapon + 1) % WEAPONS.len()));
        }
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Walk(way) => {
                    let hero = self.world.find("hero");
                    if let Some(own) = hero.and_then(|hero| self.world.get_mut::<Character>(hero)) {
                        own.walk = *way;
                    }
                }
                Command::Look(gaze) => gaze.turn(&mut self.world),
                Command::Shoot(wish) => wish.give(&mut self.world),
                Command::Take(weapon) => self.take(step, *weapon),
                Command::Watch => self.watch = !self.watch,
                Command::Again => {
                    if let Ok(new) = Self::new(&mut step.start(0, None)) {
                        *self = new;
                    }
                    return;
                }
            }
        }
        if self.world.find("yard").is_some() {
            self.bring(step);
        }
        if self.watch {
            self.play(step);
        }
        step.physics(&mut self.world, &mut self.physics);
        let mut hits = shoot::step(&mut self.world, step, &self.physics);
        hits.extend(fight::step(&mut self.world, step, &self.physics));
        hits.extend(health::step(&mut self.world));
        hit::show(&mut self.world, step, &hits);
        numbers::show(&mut self.world, step.tick, &hits);
        self.fallen +=
            hits.iter().filter(|hit| hit.is_death() && hit.blow.to != self.world.find("hero")).count() as u32;
        self.hits.extend(hits);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn draw(&self, frame: &mut Frame) {
        numbers::draw(&self.world, frame);
        shoot::draw(&self.world, frame);
        let size = frame.size;
        let white = Color::hex(0xfff6e6ff);
        if let Some((_, gun)) = self.world.all::<Gun>().find(|(one, gun)| gun.player && !self.world.has::<Hidden>(*one))
        {
            let text = if gun.magazine > 0 { format!("{} / {}", gun.shots, gun.magazine) } else { "-".into() };
            let text = if gun.now.loading > 0 { "...".into() } else { text };
            frame.rounded(Rect2::new(size - Vec2::new(236., 84.), Vec2::new(212., 60.)), 10., Color::hex(0x10141c90));
            frame.text(
                WEAPONS.get(self.weapon).copied().unwrap_or_default(),
                Vec2::new(size.x - 218., size.y - 62.),
                22.,
                white.with_alpha(0.75),
            );
            frame.text_right(&text, Vec2::new(size.x - 42., size.y - 68.), 30., white);
        }
        frame.rounded(Rect2::new(Vec2::new(24., 24.), Vec2::new(212., 60.)), 10., Color::hex(0x10141c90));
        frame.text("Fallen", Vec2::new(42., 46.), 22., white.with_alpha(0.75));
        frame.text_right(&self.fallen.to_string(), Vec2::new(218., 40.), 30., white);
        if self.world.find("hero").and_then(|hero| self.world.get::<Health>(hero)).is_some_and(Health::is_down) {
            frame.text_centered("You fell", size * 0.4 + Vec2::new(size.x * 0.1, 0.), 64., Color::hex(0xff5a48ff));
            frame.text_centered("Enter to try again", size * 0.4 + Vec2::new(size.x * 0.1, 46.), 24., white);
        }
    }
}

impl Demo {
    fn take(&mut self, step: &mut Step<Command>, weapon: usize) {
        let (Some(hero), Some(name)) = (self.world.find("hero"), WEAPONS.get(weapon)) else { return };
        shoot::take(&mut self.world, step, hero, &format!("arms/{name}"));
        self.weapon = weapon;
    }

    /// Four stand at a time, and those who fell are gone after three seconds.
    fn bring(&mut self, step: &mut Step<Command>) {
        let tick = step.tick.0;
        let old = |own: &Health| own.is_down() && own.calm > 180;
        let gone: Vec<Entity> =
            self.world.all::<Health>().filter(|(_, own)| own.team == "bones" && old(own)).map(|(one, _)| one).collect();
        for one in gone {
            self.world.despawn(one);
        }
        let count = self.world.all::<Health>().filter(|(_, own)| own.team == "bones" && !own.is_down()).count();
        if count >= 4 || !tick.is_multiple_of(50) {
            return;
        }
        let Some(hero) = self.world.find("hero").map(|hero| self.world.global(hero).origin) else { return };
        let [x, z] = PLACES[(tick / 50) as usize % PLACES.len()];
        let (prefab, most) =
            [("skeleton", 42.), ("skeleton-warrior", 70.), ("skeleton-rogue", 42.)][(tick / 50) as usize % 3];
        let place = Transform::at(Vec3::new(x, 0., z)).look_at(Vec3::new(hero.x, 0., hero.z));
        let Some(foe) = step.spawn(&mut self.world, prefab, "", place) else { return };
        self.world
            .with(foe, Health { most, team: "bones".into(), safe: 40, ..Health::default() })
            .with(foe, Fighter { harm: 7., ..Fighter::default() })
            .with(foe, Rival { rest: 90, sight: 60., ..Rival::default() })
            .with(foe, Surface("bone".into()))
            .with(foe, Voice("bones".into()));
        if let Some(sounds) = self.world.get_mut::<Sounds>(foe) {
            sounds.events.insert("swing".into(), "swing".into());
        }
        moves::play(&mut self.world, step, foe, &["spawn"], 0.);
    }

    /// It turns the camera towards the nearest one that stands, and shoots when that is in the middle.
    fn play(&mut self, step: &mut Step<Command>) {
        let tick = step.tick.0;
        if tick.is_multiple_of(260) {
            self.take(step, (tick / 260) as usize % WEAPONS.len());
        }
        let (Some(eye), Some(hero)) = (Eye::of(&self.world), self.world.find("hero")) else { return };
        let here = self.world.global(hero).origin;
        let foes = self.world.all::<Health>().filter(|(_, own)| own.team == "bones" && !own.is_down() && own.safe == 0);
        let foes: Vec<Vec3> = foes.map(|(foe, _)| health::middle(&self.world, foe)).collect();
        // Away from those who come too near, and never far from the middle of the yard.
        let middle = Vec3::new(15., 0., -13.) - here;
        let mut way = if middle.length() > 7. { middle.normalized() } else { Vec3::ZERO };
        for off in foes.iter().map(|foe| here - *foe).filter(|off| off.length() < 5.5) {
            way += Vec3::new(off.x, 0., off.z).normalized() * (2. - off.length() / 5.5);
        }
        if let Some(own) = self.world.get_mut::<Character>(hero) {
            own.walk = if way.length() > 0.3 { way.normalized() * 3. } else { Vec3::ZERO };
        }
        // The one that is near and nearly in the middle of the picture already.
        let far = |to: &Vec3| to.length() + eye.ahead().angle_to(*to) * 4.;
        let to = foes.iter().map(|foe| *foe - eye.place.origin).min_by(|one, other| far(one).total_cmp(&far(other)));
        let Some(to) = to else { return };
        let right = eye.ahead().cross(Vec3::UP).normalized();
        let off = to.normalized();
        let side = off.dot(right).to_degrees() as f32;
        let level = (off.y() - eye.ahead().y()).to_degrees() as f32;
        let behind = off.dot(eye.ahead()) < 0.;
        let yaw = if behind { 6. } else { -side * 0.24 };
        Gaze { yaw: yaw.clamp(-6., 6.), pitch: (level * 0.24).clamp(-3., 3.), ..Gaze::default() }.turn(&mut self.world);
        let blocked = {
            let ray = self.physics.ray(eye.place.origin + eye.ahead() * 3.3, eye.ahead(), 40., &Filter::all().still());
            ray.is_some_and(|wall| f64::from(wall.distance) + 3.3 < to.length() - 0.5)
        };
        // Half a metre beside the middle still hits.
        let wide = (26. / to.length() as f32).max(1.5);
        let meets = !behind && side.abs() < wide && level.abs() < wide && !blocked;
        self.world.each::<&mut Gun>(|_, gun| {
            gun.wish = gun.player
                && match gun.mode {
                    Mode::Drawn(ticks) => gun.now.drawn < ticks || !meets,
                    Mode::Single => meets && tick.is_multiple_of(3),
                    _ => meets,
                };
        });
    }
}

#[cfg(test)]
fn range() -> Result<Play<Demo>> {
    let mut play = Play::<Demo>::scene(1, "system/shoot-range")?;
    play.step(20);
    Ok(play)
}
/// A field of the gun.
#[cfg(test)]
fn set(play: &mut Play<Demo>, field: &str, value: impl Into<Value>) -> Result<()> {
    play.set(&format!("world/hero.gun/gun/{field}"), value.into())?;
    Ok(())
}
#[cfg(test)]
fn gun(play: &Play<Demo>) -> Gun {
    let world = &play.game().world;
    world.find("hero.gun").and_then(|gun| world.get::<Gun>(gun)).cloned().unwrap_or_default()
}
#[cfg(test)]
fn taken(play: &Play<Demo>) -> Vec<f32> {
    play.game().hits.iter().map(|hit| hit.taken).collect()
}

#[test]
fn a_shot_takes_a_round_and_hurts_less_from_afar_and_more_in_the_head() -> Result<()> {
    let mut play = range()?;
    set(&mut play, "at", json!({ "Entity": "bones" }))?;
    play.press("shoot").step(20);
    assert_eq!((taken(&play), gun(&play).shots), (vec![12.], 5));
    set(&mut play, "at", json!({ "Point": [0, 1.55, -8] }))?;
    play.press("shoot").step(20);
    assert_eq!(taken(&play), [12., 24.]);
    assert!(play.game().hits[1].head);
    set(&mut play, "full", 0)?;
    set(&mut play, "range", 16)?;
    set(&mut play, "at", json!({ "Entity": "bones" }))?;
    play.press("shoot").step(20);
    let far = taken(&play)[2];
    assert!((8. ..9.).contains(&far), "about half of the way costs a third: {far}");
    play.check()
}

/// Who sees a copy of his weapon before his eyes sees the flash at that, also when he runs on.
#[test]
fn the_flash_stays_at_the_muzzle_that_is_seen() -> Result<()> {
    let mut play = range()?;
    let world = &mut play.game_mut().world;
    let place = Transform { scale: Vec3::splat(2.), ..Transform::at(Vec3::new(3., 1., 0.)) };
    let copy = world.spawn("copy");
    world.insert(copy, place);
    let gun = world.find("hero.gun").unwrap();
    world.insert(gun, moves::Seen { copy: Some(copy), jerk: 0. });
    play.press("shoot").step(1);
    let world = &mut play.game_mut().world;
    world.get_mut::<Transform>(copy).unwrap().position.x = 5.;
    let flash = world.children(copy)[0];
    assert!((world.global(flash).origin - Vec3::new(5., 1., -0.84)).length() < 0.01, "{:?}", world.global(flash));
    play.check()
}

#[test]
fn an_empty_gun_is_loaded_with_what_is_left() -> Result<()> {
    let mut play = range()?;
    set(&mut play, "mode", "Automatic")?;
    set(&mut play, "spare", 4)?;
    play.hold("shoot").step(9 * 6);
    assert_eq!((gun(&play).shots, gun(&play).spare), (0, Some(4)));
    play.step(12);
    assert!(gun(&play).now.loading > 0);
    play.release("shoot").step(80);
    assert_eq!((gun(&play).shots, gun(&play).spare), (4, Some(0)));
    play.press("reload").step(5);
    assert_eq!(gun(&play).now.loading, 0, "there is nothing to load");
    // One with a single bolt loads by itself.
    set(&mut play, "alone", true)?;
    set(&mut play, "spare", 9)?;
    set(&mut play, "shots", 1)?;
    play.press("shoot").step(9 + 80);
    assert_eq!((gun(&play).shots, gun(&play).spare), (6, Some(3)));
    play.check()
}

#[test]
fn a_burst_shoots_three_times_and_then_waits() -> Result<()> {
    let mut play = range()?;
    set(&mut play, "mode", json!({ "Burst": 3 }))?;
    set(&mut play, "every", 5)?;
    play.press("shoot").step(13);
    assert_eq!(gun(&play).shots, 3);
    play.step(30);
    assert_eq!(gun(&play).shots, 3);
    play.check()
}

#[test]
fn recoil_opens_the_spread_and_calm_closes_it() -> Result<()> {
    let mut play = range()?;
    for (name, value) in [("recoil", 2.), ("worst", 5.), ("calm", 6.), ("every", 4.)] {
        set(&mut play, name, value)?;
    }
    set(&mut play, "mode", "Automatic")?;
    play.hold("shoot").step(20).release("shoot");
    let heat = gun(&play).now.heat;
    assert!((3. ..5.).contains(&heat), "{heat}");
    play.step(60);
    assert_eq!(gun(&play).now.heat, 0.);
    play.check()
}

#[test]
fn an_arrow_flies_in_a_curve_hits_and_stays_in_the_body() -> Result<()> {
    let mut play = range()?;
    set(&mut play, "flies", "shots/arrow")?;
    set(&mut play, "at", json!({ "Entity": "bones" }))?;
    play.press("shoot").step(8);
    assert_eq!(taken(&play), [0.; 0], "it is still on its way");
    play.step(20);
    assert_eq!(taken(&play), [12.]);
    let world = &play.game().world;
    let (arrow, _) = world.all::<Shot>().find(|(_, shot)| shot.stuck).expect("the arrow is still there");
    let bones = world.find("bones").expect("the target");
    let above = std::iter::successors(Some(arrow), |one| world.parent(*one)).any(|one| one == bones);
    assert!(above, "it moves with the body");
    assert!((world.global(arrow).origin - health::middle(world, bones)).length() < 0.6);
    play.step(12 * 60);
    assert_eq!(play.game().world.all::<Shot>().count(), 0);
    play.check()
}

#[test]
fn a_grenade_explodes_near_several_and_not_through_a_wall() -> Result<()> {
    let mut play = range()?;
    set(&mut play, "flies", "shots/grenade")?;
    set(&mut play, "harm", 60)?;
    set(&mut play, "at", json!({ "Point": [2, 0, -7] }))?;
    play.press("shoot").step(200);
    let all = taken(&play);
    assert!(all.len() == 1 && (15. ..60.).contains(&all[0]), "{all:?}");
    // On the other side of the wall.
    play.set("world/bones/transform/position", json!([0, 0, -13]))?;
    play.press("shoot").step(200);
    assert_eq!(taken(&play).len(), 1);
    play.check()
}

#[test]
fn a_barrel_sets_off_the_next_throws_what_is_loose_and_hurts_nobody_behind_a_wall() -> Result<()> {
    let mut play = range()?;
    let world = &mut play.game_mut().world;
    let mut stand = |at: Vec3| {
        let one = world.spawn("barrel");
        world.insert(one, Transform::at(at));
        world.insert(one, Collider { shape: Shape::Cylinder { radius: 0.35, height: 1. }, ..Collider::default() });
        one
    };
    let [first, next, hidden, loose] =
        [[2.5, 0.5, -8.], [4.5, 0.5, -8.], [2.5, 0.5, -13.], [2.5, 0.5, -5.5]].map(|[x, y, z]| stand(vec3(x, y, z)));
    for one in [first, next, hidden] {
        world.insert(one, Health::new(20., ""));
        world.insert(one, Blast::default());
    }
    world.insert(loose, Body::default());
    play.step(10);
    let world = &mut play.game_mut().world;
    assert!(world.global(loose).origin.distance_to(vec3(2.5, 0.5, -5.5)) < 0.05, "it stands");
    health::hurt(world, health::Blow { to: Some(first), harm: 50., ..Default::default() });
    play.step(3);
    assert!(play.game().world.contains(first), "the fuse still burns");
    play.step(5);
    let world = &play.game().world;
    assert!(!world.contains(first) && world.contains(next), "one after the other");
    play.step(60);
    let world = &play.game().world;
    assert!(!world.contains(next) && world.get::<Health>(hidden).is_some_and(|own| own.lost == 0.));
    let of = |name: &str| play.game().hits.iter().filter(|hit| hit.blow.to == world.find(name)).count();
    assert_eq!((of("bones"), of("hero")), (1, 0), "{:?}", play.game().hits);
    assert!(world.global(loose).origin.distance_to(vec3(2.5, 0.5, -5.5)) > 1., "it flew");
    play.check()
}

#[test]
fn magic_turns_to_its_target_and_a_friend_is_safe() -> Result<()> {
    let mut play = range()?;
    set(&mut play, "flies", "shots/magic")?;
    set(&mut play, "at", json!({ "Point": [4, 1, -8] }))?;
    play.press("shoot").step(120);
    assert_eq!(taken(&play), [12.]);
    play.set("world/bones/health/team", "us")?;
    play.press("shoot").step(120);
    assert_eq!(taken(&play).len(), 1);
    assert!(play.game().hits.iter().all(|hit| hit.outcome == Outcome::Hurt));

    // Whoever aims with the camera hits where he looks, and not somebody far beside it.
    play.set("world/bones/health/team", "them")?;
    set(&mut play, "at", "camera")?;
    play.set("world/camera/rig/kind", "behind")?;
    play.set("world/camera/rig/pitch", -3)?;
    let aims = |play: &mut Play<Demo>, yaw: i32| -> Result<usize> {
        play.set("world/camera/rig/yaw", yaw)?;
        play.step(90);
        let before = play.game().hits.len();
        play.press("shoot").step(120);
        Ok(play.game().hits.len() - before)
    };
    assert_eq!((aims(&mut play, -25)?, aims(&mut play, -3)?), (0, 1));
    play.check()
}

#[test]
fn a_bow_shoots_when_it_is_let_go_and_harder_the_longer_it_was_drawn() -> Result<()> {
    let mut play = range()?;
    for (name, value) in [("flies", json!("shots/arrow")), ("mode", json!({ "Drawn": 30 })), ("harm", json!(40))] {
        set(&mut play, name, value)?;
    }
    set(&mut play, "at", json!({ "Entity": "bones" }))?;
    play.hold("shoot").step(6).release("shoot").step(60);
    assert_eq!(taken(&play), [0.; 0], "a short pull is no shot");
    play.hold("shoot").step(16).release("shoot").step(60);
    play.hold("shoot").step(60).release("shoot").step(60);
    let all = taken(&play);
    assert!(all.len() == 2 && (15. ..30.).contains(&all[0]) && all[1] == 40., "{all:?}");
    play.check()
}

#[test]
fn every_weapon_can_be_taken_shoots_and_keeps_its_shots() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.step(30);
    play.press("shoot").step(20);
    for (at, name) in WEAPONS.iter().enumerate().skip(1) {
        play.press(name).step(10).hold("shoot").step(60).release("shoot").step(4);
        let world = &play.game().world;
        let seen: Vec<_> = world.all::<Gun>().filter(|(one, _)| !world.has::<Hidden>(*one)).collect();
        assert_eq!((seen.len(), play.game().weapon), (1, at));
        assert!(seen[0].1.now.calm < 70, "{name} does not shoot");
        let nocked = world.all::<shoot::Nocked>().filter(|(one, _)| !world.has::<Hidden>(*one)).count();
        assert!(nocked == 0 || *name == "bow");
    }
    play.press("pistol").step(2);
    let world = &play.game().world;
    let pistol = world.find("hero.pistol").and_then(|gun| world.get::<Gun>(gun)).map(|gun| gun.shots);
    assert_eq!(pistol, Some(11));
    assert_eq!(world.all::<Gun>().count(), WEAPONS.len());
    play.check()
}
