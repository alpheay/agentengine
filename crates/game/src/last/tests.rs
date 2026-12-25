use super::*;
use crate::prelude::*;
use crate::session::Session;
use std::cell::Cell;

thread_local! {
    /// Stands for a table that somebody edits while the game runs.
    static PUSH: Cell<f32> = const { Cell::new(0.1) };
}

/// A box that is pushed and hops. What it does depends on every tick before.
#[derive(Clone, Reflect)]
struct Track {
    world: World,
    speed: f32,
    #[reflect(skip)]
    seen: u32,
}
#[derive(Clone, Reflect)]
enum Command {
    Walk(f32),
    Jump,
    Shove,
}
impl Game for Track {
    const NAME: &str = "track";
    type Command = Command;
    fn settings(settings: &mut Settings) {
        settings.bindings.axis("walk", ["a/d"]).action("jump", ["space"]);
    }
    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.world();
        let (hero, eye) = (world.spawn("hero"), world.spawn("eye"));
        world.with(hero, Transform::default()).with(hero, Mesh::cube(1.));
        world.with(eye, Transform::at(Vec3::new(0., 0., 10.))).with(eye, Camera::fov(50.));
        Ok(Self { world, speed: 0., seen: 0 })
    }
    fn controls(&self, controls: &Controls, commands: &mut Vec<Command>) {
        let walk = controls.axis("walk");
        commands.extend((walk != 0.).then_some(Command::Walk(walk)));
        commands.extend(controls.pressed("jump").then_some(Command::Jump));
    }
    fn step(&mut self, step: &mut Step<Command>) {
        self.seen += 1;
        let Some(place) = self.world.find("hero").and_then(|hero| self.world.get_mut::<Transform>(hero)) else {
            panic!("the hero is gone");
        };
        for command in step.commands {
            match command {
                Command::Walk(by) => self.speed += by * PUSH.get(),
                Command::Jump => place.position.y += 1.,
                Command::Shove => self.speed += 1.,
            }
        }
        self.speed *= 0.97;
        place.position.x = (place.position.x + self.speed / 60.) * 0.98;
        place.position.y *= 0.95;
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

fn host() -> (tempfile::TempDir, Host<Track>) {
    let root = tempfile::tempdir().unwrap();
    let mut host = Host::new(Session::<Track>::new(1, None, root.path().into()).unwrap());
    host.size = [320, 180];
    host.remember();
    (root, host)
}
/// Play as somebody does who is at the keys, and note where the state was after each tick.
fn play(host: &mut Host<Track>, ticks: u64) -> Vec<(u64, u64)> {
    let one = |host: &mut Host<Track>| {
        match host.session.tick.0 % 100 {
            10 => drop(host.key("d", true, None).unwrap()),
            40 => drop(host.key("d", false, None).unwrap()),
            60 => drop(host.key("space", true, Some(1)).unwrap()),
            80 => host.session.send(Command::Shove),
            _ => {}
        }
        host.step();
        (host.session.tick.0, host.session.hash())
    };
    (0..ticks).map(|_| one(host)).collect()
}
/// The same ticks once more, from the history.
fn again(host: &mut Host<Track>, ticks: u64) -> (Vec<(u64, u64)>, Option<u64>) {
    let mut seen = Vec::new();
    let astray = host.recall(ticks, |host, tape, there| {
        host.replay_last(tape, there, &mut |_| Ok(()), &mut |host, moment| {
            seen.extend((moment.left < there).then(|| (host.session.tick.0, host.session.hash())));
            Ok(true)
        })
    });
    (seen, astray.unwrap())
}

#[test]
fn the_last_seconds_can_be_seen_again() {
    let (_root, mut host) = host();
    let whole = |_: &mut Host<Track>| Ok(Filming::default());
    assert!(host.film_last(60, &mut { whole }).unwrap_err().cause.contains("nothing has happened"));
    let went = play(&mut host, 2500);
    let live = host.session.hash();
    // Of a time that is over some is forgotten, and at least half a minute is there.
    for ticks in [1, 90, 300, 1800] {
        let (seen, astray) = again(&mut host, ticks);
        assert_eq!((seen.as_slice(), astray), (&went[2500 - ticks as usize..], None), "{ticks}");
    }
    let (strip, pressed) = host.film_last(300, &mut { whole }).unwrap();
    assert_eq!((strip.ticks, strip.frames[0].0, strip.note.as_str()), (300, 2200, ""));
    assert!(strip.frames.len() > 4, "{:?}", strip.frames);
    assert_eq!(
        pressed,
        "pressed, at which second: walk (d) 0.2-0.7, 1.8-2.3, 3.5-4.0; jump (space) 1.0, 2.7, 4.3; \
         sent shove 1.3, 3.0, 4.7"
    );
    assert_eq!((host.session.tick.0, host.session.hash()), (2500, live), "the game itself stays as it is");

    // Ticks count from the start of these seconds, and whoever was never there is told.
    let at = |host: &mut Host<Track>| host.filming(&json!({"at": ["+4", 2499], "around": "hero"}));
    assert_eq!(host.film_last(100, &mut { at }).unwrap().0.frames, [(2404, 4), (2499, 99)]);
    let nobody = |_: &mut Host<Track>| Ok(Filming { around: Some("hera".into()), ..Filming::default() });
    assert!(host.film_last(9, &mut { nobody }).unwrap_err().fix.contains("`hero`"));
    assert!(host.film.is_none() && host.film_last(9, &mut { whole }).is_ok());
    let (strip, _) = host.film_last(60 * 60, &mut { whole }).unwrap();
    assert!((1800..=2640).contains(&strip.ticks) && strip.note.starts_with("only the last"), "{}", strip.note);
}

#[test]
fn what_somebody_changes_is_seen_and_told() {
    let (_root, mut host) = host();
    let mut went = play(&mut host, 100);
    let saved = host.session.save();
    went.extend(play(&mut host, 100));
    host.session.load(&saved).unwrap();
    went.extend(play(&mut host, 50));
    // Between two ticks nothing has passed, so the last of them counts.
    host.session.state.game.speed = 9.;
    host.session.edited();
    host.session.state.game.speed = 3.;
    host.session.edited();
    went.extend(play(&mut host, 50));
    assert_eq!(again(&mut host, 1000), (went.clone(), None));
    let (strip, _) = host.film_last(120, &mut |_| Ok(Filming::default())).unwrap();
    assert!(strip.note.contains("2 times, first at tick 200 and last at tick 150"), "{}", strip.note);
    let (strip, _) = host.film_last(60, &mut |_| Ok(Filming::default())).unwrap();
    assert!(strip.note.starts_with("at tick 150 the game was changed"), "{}", strip.note);

    // Somebody drags a slider. The copies stay few, and the seconds before are not forgotten for them.
    for _ in 0..200 {
        host.session.state.game.speed += 0.01;
        host.session.edited();
        went.extend(play(&mut host, 1));
    }
    let tape = host.history.as_ref().unwrap();
    assert!(tape.starts().count() <= 8 && tape.len() < 340, "{} {}", tape.starts().count(), tape.len());
    let (strip, _) = host.film_last(1000, &mut |_| Ok(Filming::default())).unwrap();
    assert!(strip.note.contains("too often to keep all of it"), "{}", strip.note);
    let (seen, astray) = again(&mut host, 1000);
    assert!(astray.is_none() && seen.iter().all(|one| went.contains(one)));
    assert_eq!((seen[0], seen[seen.len() - 1]), (went[0], went[went.len() - 1]));

    // A table that has changed says that the past was another one.
    play(&mut host, 300);
    PUSH.set(0.2);
    play(&mut host, 1);
    let (strip, _) = host.film_last(200, &mut |_| Ok(Filming::default())).unwrap();
    PUSH.set(0.1);
    assert!(strip.note.contains("not go exactly as it went"), "{}", strip.note);
}

#[test]
fn a_game_goes_back_and_on_from_there() {
    let (_root, mut host) = host();
    let went = play(&mut host, 700);
    assert_eq!(host.back(200).unwrap(), Tick(500));
    assert_eq!((host.session.tick.0, host.session.hash()), went[499]);
    // The same hands lead to the same end, and the past is still there.
    assert_eq!(play(&mut host, 200), went[500..]);
    assert_eq!(again(&mut host, 650), (went[50..].to_vec(), None));
    host.back(1).unwrap();
    assert_eq!(host.back(99).unwrap(), Tick(600));
    assert_eq!(again(&mut host, 100), (went[500..600].to_vec(), None));
    assert!(host.back(900).unwrap_err().cause.contains("only the last 10 s"));
    host.session.record().unwrap();
    assert!(host.back(60).unwrap_err().cause.contains("recording"));
    host.session.finish().unwrap();

    // A game that has stopped goes on from before that.
    play(&mut host, 20);
    let hero = host.session.state.game.world.find("hero").unwrap();
    host.session.state.game.world.despawn(hero);
    host.session.edited();
    host.step();
    assert!(host.session.broken.is_some());
    let (strip, _) = host.film_last(30, &mut |_| Ok(Filming::default())).unwrap();
    assert!(strip.note.contains("the game stopped"), "{}", strip.note);
    assert_eq!(host.back(11).unwrap(), Tick(610));
    assert!(host.session.broken.is_none());
    play(&mut host, 5);
    assert_eq!(host.session.tick, Tick(615));
}
