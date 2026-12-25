//! Somebody jumps from island to island, over moving and falling platforms, to the tower on the snow.
use crate::kit::platforms::{self, Done};
use crate::kit::{doors, health};
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    /// What has happened, newest last.
    pub done: Vec<Done>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// Metres per second, in the world.
    Walk(Vec3),
    Jump,
    /// The button is up again: a short jump.
    Fall,
    Look(Gaze),
}

/// A jump of 2.3 metres.
const JUMP: f32 = 10.2;

impl Game for Demo {
    const NAME: &str = "platforms";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.bindings.axis("side", ["a/d", "left/right", "pad left x"]);
        settings.bindings.axis("ahead", ["s/w", "down/up", "pad left y"]);
        settings.bindings.action("jump", ["space", "pad south"]);
    }
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("level/platforms")?, physics: Physics::new(), done: Vec::new() })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        let Some(hero) = self.world.find("hero") else { return };
        for command in step.commands {
            if let Command::Look(look) = command {
                look.turn(&mut self.world);
            }
            let Some(own) = self.world.get_mut::<Character>(hero) else { continue };
            match command {
                Command::Walk(way) => own.walk = *way,
                Command::Jump if own.on_ground => own.jump = JUMP,
                Command::Fall if own.velocity.y > 5. => own.velocity.y = 5.,
                _ => {}
            }
        }
        health::step(&mut self.world);
        let mut done = platforms::step(&mut self.world, step, &self.physics);
        done.hits.extend(doors::step(&mut self.world, step, &self.physics).hits);
        if done != Done::default() {
            self.done.push(done);
        }
        step.physics(&mut self.world, &mut self.physics);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        let yaw = self.world.first::<Rig>().and_then(|(_, rig)| rig.yaw).unwrap_or(0.);
        let walk = input.vector("side", "ahead");
        let way = Vec3::new(walk.x, 0., -walk.y).rotated(Vec3::UP, f64::from(yaw).to_radians());
        send.push(Command::Walk(way * 5.5));
        if input.pressed("jump") {
            send.push(Command::Jump);
        }
        if input.released("jump") {
            send.push(Command::Fall);
        }
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
    }
}

#[cfg(test)]
use crate::kit::platforms::{Glides, Island, Jumper, Prize};
#[cfg(test)]
use agentengine_game::world::{Maker, Parts};

/// Walk to a place on the ground, with a short jump wherever `leaps` says so.
#[cfg(test)]
fn go(play: &mut Play<Demo>, to: [f32; 2], leaps: impl Fn(Vec3) -> bool) -> Result<()> {
    let to = Vec3::new(to[0], 0., to[1]);
    let mut since = 99;
    for _ in 0..900 {
        since += 1;
        let at = hero(play);
        let way = Vec3::new(to.x - at.x, 0., to.z - at.z);
        if way.length() < 0.25 {
            play.axis("side", 0.).axis("ahead", 0.).step(1);
            return Ok(());
        }
        if leaps(at) && since > 20 {
            play.press("jump");
            since = 0;
        }
        // As a player does it, seen from the camera.
        let yaw = play.game().world.first::<Rig>().unwrap().1.yaw.unwrap_or(0.);
        let push = way.normalized().rotated(Vec3::UP, -f64::from(yaw).to_radians()) * way.length().min(1.);
        play.axis("side", push.x.into()).axis("ahead", (-push.z).into()).step(1);
    }
    Err(Fault::new(format!("the hero did not come to {to:?}, but to {:?}", hero(play))))
}
#[cfg(test)]
fn hero(play: &Play<Demo>) -> Vec3 {
    let world = &play.game().world;
    world.global(world.find("hero").unwrap()).origin
}
#[cfg(test)]
fn has(play: &Play<Demo>, what: &str) -> u32 {
    let jumper = play.game().world.first::<Jumper>().unwrap().1;
    jumper.has.get(what).copied().unwrap_or_default()
}
#[cfg(test)]
fn put(play: &mut Play<Demo>, at: [f32; 3]) -> Result<()> {
    play.set("world/hero/transform/position", json!(at))?;
    play.set("world/hero/character/velocity", json!([0, 0, 0]))?;
    play.step(5);
    Ok(())
}

/// From the first island to the tower: over the ferry, up with the spring, over what falls, and up with the lift.
#[test]
fn somebody_can_play_it_to_the_end() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.step(20);
    let still = |_: Vec3| false;
    go(&mut play, [5., -5.], still)?;
    go(&mut play, [12.5, -5.], still)?;
    assert!(has(&play, "coin") >= 3, "{}", has(&play, "coin"));
    go(&mut play, [15.2, -5.], still)?;
    // The ferry comes back every few seconds, and takes the hero along who only stands on it.
    let ferry = |game: &Demo| game.world.global(game.world.find("ferry").unwrap()).origin.x;
    play.until(700, |game| ferry(game) < 18.25)?;
    go(&mut play, [18.2, -5.], still)?;
    play.until(700, |game| ferry(game) > 26.15)?;
    assert!((hero(&play).x - 26.2).abs() < 0.3, "it left somebody behind: {:?}", hero(&play));
    go(&mut play, [30., -3.], still)?;
    assert!(play.game().done.iter().any(|done| !done.reached.is_empty()), "the flag");

    // The spring throws up to the plateau, 4 m higher.
    let up = |play: &mut Play<Demo>| -> Result<f32> {
        go(play, [31., -5.], |_| false)?;
        let mut top = 0_f32;
        for _ in 0..60 {
            play.step(1);
            top = top.max(hero(play).y);
        }
        Ok(top)
    };
    let top = up(&mut play)?;
    assert!((top - 0.28 - 4.5).abs() < 0.15, "it throws {top} m high");

    go(&mut play, [32.4, -3.4], still)?;
    go(&mut play, [39., -4.6], still)?;
    go(&mut play, [39., -11.4], still)?;
    let edges = |at: Vec3| at.z < -11.6 && at.z > -12. || at.z < -14.5 && at.z > -15. || at.z < -17.7 && at.z > -18.2;
    go(&mut play, [39., -14.], edges)?;
    go(&mut play, [40.2, -17.2], edges)?;
    go(&mut play, [38.8, -20.4], edges)?;
    go(&mut play, [39., -24.], |at| at.z < -20.8 && at.z > -21.4)?;
    assert!(hero(&play).y > 1.9 && play.game().done.iter().filter(|done| !done.shaken.is_empty()).count() == 3);
    // Below the ball while it is on one side.
    go(&mut play, [42.6, -28.], still)?;
    play.until(400, |game| {
        let ball = game.world.global(game.world.find("ball.chain.ball").unwrap()).origin;
        (ball.z + 28.).abs() > 1.8
    })?;
    go(&mut play, [49.6, -28.], still)?;
    play.until(400, |game| game.world.global(game.world.find("lift").unwrap()).origin.y > 6.99)?;
    go(&mut play, [60.2, -23.], still)?;
    assert!(play.game().done.iter().any(|done| done.won.is_some()), "{:?}", hero(&play));
    let health = play.get("world/hero/health/lost")?;
    assert_eq!(health, 0., "nothing has hurt on the way");
    play.check()
}

#[test]
fn whoever_falls_comes_back_to_the_last_flag_with_less_health() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.step(10);
    let begin = hero(&play);
    put(&mut play, [-3., 0., 0.])?;
    play.until(200, |game| game.done.iter().any(|done| !done.returned.is_empty()))?;
    assert!((hero(&play) - begin).length() < 0.6, "before the first flag it is the beginning: {:?}", hero(&play));
    assert_eq!(play.get("world/hero/health/lost")?, 1.);

    put(&mut play, [30., 0.2, -3.])?;
    play.step(30);
    let flag = play.game().world.find("garden.flag").unwrap();
    assert!(play.game().world.get::<platforms::Flag>(flag).unwrap().is_up);
    // The third fall is the end of the hero, who is back with all health.
    for _ in 0..2 {
        put(&mut play, [30., 0., 6.])?;
        play.step(200);
    }
    assert!((hero(&play) - Vec3::new(30., 0., -3.)).length() < 1., "{:?}", hero(&play));
    assert_eq!(play.get("world/hero/health/lost")?, 0.);
    play.check()
}

#[test]
fn what_falls_holds_for_a_moment_and_comes_back() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    let high = |play: &Play<Demo>| play.get("world/fall-1/transform/position/y").unwrap();
    put(&mut play, [39., 0.35, -14.])?;
    play.step(30);
    assert!((high(&play) - 0.3).abs() < 1e-3 && hero(&play).y > 0.25);
    play.step(60);
    assert!(high(&play) < -1.);
    play.step(170);
    assert!((high(&play) - 0.3).abs() < 1e-3);
    play.check()
}

/// The numbers of the way alone, without a game.
#[test]
fn a_platform_goes_from_stop_to_stop() {
    let stops = vec![Vec3::new(4., 0., 0.), Vec3::new(4., 2., 0.)];
    let glides = Glides { stops, speed: 2., wait: 1., ..Glides::default() };
    let at = |time: f32| glides.shift(time).0;
    let near = |a: Vec3, b: [f32; 3]| (a - Vec3::new(b[0], b[1], b[2])).length() < 1e-4;
    // One second of rest, two of way, rest, one up, rest, one down, rest, two back.
    assert!(near(at(0.5), [0., 0., 0.]) && near(at(2.), [2., 0., 0.]) && near(at(3.5), [4., 0., 0.]));
    assert!(near(at(5.), [4., 2., 0.]) && near(at(7.), [4., 0., 0.]) && near(at(10.), [0., 0., 0.]));
    assert!(near(at(12.), [2., 0., 0.]), "again: {:?}", at(12.));
    let round = Glides { round: true, ..glides };
    let long = 4. + 20_f32.sqrt() / 2.;
    assert!(near(round.shift(4. + 1. + 1. + (long - 4.) / 2.).0, [2., 1., 0.]));
}

#[cfg(test)]
fn made(island: Island) -> Parts {
    let mut parts = Parts::default();
    island.make(&mut parts);
    parts
}

#[test]
fn an_island_has_one_collider_and_only_the_sides_that_can_be_seen() {
    let count = |parts: &Parts, what: &str| {
        let file = format!("models/platforms/{what}.glb");
        parts.list.iter().filter(|part| part.table["mesh"]["model"]["file"] == file.as_str()).count()
    };
    let parts = made(Island { rows: "0000\n0110\n0110\n0000".into(), deco: 0., ..Island::default() });
    assert!(parts.mistakes.is_empty());
    // Four corners outside, and four of the hill, which stand on turf.
    assert_eq!(count(&parts, "cap-corner"), 8);
    // Two for each cell along the side, and two for each side of the hill.
    assert_eq!(count(&parts, "cap-edge"), 4 * 6 + 4 * 2);
    assert_eq!(count(&parts, "wall-corner") + count(&parts, "wall-edge") + count(&parts, "wall-edge-b"), 0);
    // What is left of the quarters, and three below the foot of each cell of the hill, where the sky would be seen.
    assert_eq!(count(&parts, "cap-full"), 16 * 4 - 8 - (4 * 6 + 4 * 2) + 4 * 3);
    assert!(parts.list.iter().filter(|part| part.name != "solid").all(|part| part.table["fades"]["to"] == 1));
    let solid = parts.list.iter().find(|part| part.name == "solid").unwrap();
    let boxes = solid.table["collider"]["shape"]["compound"]["parts"].as_array().unwrap().len();
    assert_eq!(boxes, 5, "four around the hill, and the hill");
}

#[test]
fn mistakes_of_an_island_say_where_they_are() {
    let rows = |rows: &str| Island { rows: rows.into(), ..Island::default() };
    for (island, cause, fix) in [
        (rows("0x0"), "`x` is no ground, in row 1, column 2", "is for `things`"),
        (rows("0>2"), "goes from 0 to 2, and 1 cell of slope rise by 1", "write 2 of them in a row"),
        (rows("0<0"), "goes from 0 to 0", "the arrow points up"),
        (rows("..^."), "begins and ends at nothing, in row 1, column 3", "ground with a number"),
        (Island { things: "q".into(), ..rows("0") }, "nobody knows the letter `q`", "legend = { q = "),
        (Island { things: "c\nc".into(), ..rows("0") }, "`things` has 2 rows and `rows` has 1", "the same size"),
    ] {
        let told = made(island.clone()).mistakes;
        assert_eq!(told.len(), 1, "{}: {told:?}", island.rows);
        assert!(told[0].cause.contains(cause) && told[0].fix.contains(fix), "{told:?}");
    }
}

/// Over a hole there is no ground to stand on, and the nearest one can change.
#[test]
fn a_thing_can_say_how_high_it_is() {
    let legend: std::collections::BTreeMap<String, Value> =
        [("n".into(), json!({"prefab": "platforms/cloud", "high": 3, "at": [0, 0.5, 0]}))].into();
    for rows in ["0..", "2.."] {
        let island = Island { rows: rows.into(), things: "..n".into(), legend: legend.clone(), ..Island::default() };
        let parts = made(island);
        assert!(parts.mistakes.is_empty(), "{:?}", parts.mistakes);
        let cloud = parts.list.iter().find(|part| part.name == "cloud").unwrap();
        assert_eq!((cloud.table["at"][1].as_f64(), cloud.table.get("high")), (Some(3.5), None));
    }
    let legend = [("n".into(), json!({"prefab": "platforms/cloud", "high": "3"}))].into();
    let told = made(Island { rows: "0".into(), things: "n".into(), legend, ..Island::default() }).mistakes;
    assert!(told[0].cause.contains("this is no number"), "{told:?}");
}

#[test]
fn a_prize_is_taken_once_and_can_come_back() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.step(2);
    let coin = play.game().world.find("air.coin-1").unwrap();
    play.game_mut().world.get_mut::<Prize>(coin).unwrap().again = 1.;
    for count in [1, 2] {
        // Beside the gap, where it falls again.
        put(&mut play, [20., 0.6, -5.])?;
        assert_eq!(has(&play, "coin"), count);
        play.step(110);
    }
    assert!(play.game().world.contains(coin));
    assert!(play.sounds().contains(&"coin"), "{:?}", play.sounds());
    play.check()
}

/// Its own ticks begin again, but the streak of the hero is from later ones.
#[test]
fn a_coin_in_a_loaded_game_begins_a_new_streak() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.step(10);
    play.set("world/hero/jumper/streak", json!([90_000, 4]))?;
    go(&mut play, [5., -5.], |_| false)?;
    let jumper = play.game().world.first::<Jumper>().unwrap().1;
    assert!(has(&play, "coin") > 0 && jumper.streak.0 < 90_000, "{:?}", jumper.streak);
    Ok(())
}
