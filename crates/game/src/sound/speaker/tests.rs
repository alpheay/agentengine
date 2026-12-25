//! The loudspeaker without a device: what comes out is measured.
use super::super::parts::{Echo, Hearing, Music, Room};
use super::super::wav;
use super::*;
use agentengine_audio::{Frame, Offline};
use agentengine_core::Transform3D;
use agentengine_physics::{Collider, Physics};
use agentengine_reflect::Reflect;
use agentengine_world::Transform;
use std::path::Path;

const PICTURE: usize = RATE as usize / 60;

struct Stage {
    folder: tempfile::TempDir,
    library: Library,
    speaker: Speaker,
    room: Offline,
    world: World,
    physics: Physics,
    ear: Vec3,
    wanted: Preferences,
}
impl Stage {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let (controller, mixer) = Mixer::new(RATE);
        Self {
            library: Library::new(folder.path().to_owned()),
            folder,
            speaker: Speaker::with(controller, Device::Opening(None)),
            room: Offline::new(mixer),
            world: World::new(),
            physics: Physics::new(),
            ear: Vec3::ZERO,
            wanted: Preferences::default(),
        }
    }
    fn file(&mut self, name: &str, bytes: impl AsRef<[u8]>) {
        let path = self.folder.path().join("assets").join(name);
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(""))).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    fn at(&mut self, x: f32, y: f32, z: f32) -> Entity {
        let entity = self.world.spawn("thing");
        self.world.with(entity, Transform::at(Vec3::new(x, y, z)));
        entity
    }
    fn wall(&mut self, place: [f32; 3], size: [f32; 3]) {
        let entity = self.at(place[0], place[1], place[2]);
        self.world.with(entity, Collider::cuboid(Vec3::new(size[0], size[1], size[2])));
    }
    fn around<R>(&mut self, ask: impl FnOnce(&mut Speaker, &Around, &Preferences, &Library) -> R) -> R {
        let Self { speaker, physics, world, ear, library, wanted, .. } = self;
        let walls = |from, to, flat| physics.wall_between(from, to, flat);
        let ear = Ear::Space(Transform3D { origin: *ear, ..Transform3D::IDENTITY });
        ask(speaker, &Around { world: Some(world), ear, walls: &walls, usual: None }, wanted, library)
    }
    fn play(&mut self, sound: Sound) {
        self.around(|speaker, around, _, library| speaker.play(vec![Cue::plain(sound, library)], around, library));
    }
    fn tune(&mut self, tune: Option<&Tune>, stingers: &[&str]) {
        let stingers = stingers.iter().map(|name| (*name).to_owned()).collect();
        self.speaker.music(tune, stingers, &self.library);
    }
    /// What is heard in the next pictures.
    fn listen(&mut self, pictures: usize) -> Vec<Frame> {
        for _ in 0..pictures {
            self.around(|speaker, around, wanted, library| speaker.listen(around, wanted, library, 1. / 60.));
            self.room.advance(PICTURE);
        }
        std::mem::take(&mut self.room.frames)
    }
    /// Wait until the files are open and play.
    fn arrive(&mut self, tune: &Tune) {
        for _ in 0..500 {
            self.tune(Some(tune), &[]);
            if self.speaker.band.coming.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("the music never came");
    }
}
fn side(heard: &[Frame], i: usize) -> f32 {
    (heard.iter().map(|f| f[i] * f[i]).sum::<f32>() / heard.len() as f32).sqrt()
}
fn loud(heard: &[Frame]) -> f32 {
    side(heard, 0).hypot(side(heard, 1))
}
/// The largest step from one sample to the next. A click is a large one.
fn jump(heard: &[Frame]) -> f32 {
    heard.windows(2).map(|pair| (pair[1][0] - pair[0][0]).abs().max((pair[1][1] - pair[0][1]).abs())).fold(0., f32::max)
}
fn tone(seconds: f32, hertz: f32, loud: f32) -> Vec<i16> {
    let wave = |i: usize| (i as f32 / 48000. * hertz * std::f32::consts::TAU).sin() * loud * 32767.;
    (0..(seconds * 48000.) as usize).map(|i| wave(i).round() as i16).collect()
}

#[test]
fn a_sound_that_goes_on_follows_its_entity() {
    let mut stage = Stage::new();
    let fire = stage.at(6., 0., 0.);
    stage.world.with(fire, SoundSource::new("fire"));
    let place = |stage: &mut Stage, x: f32| stage.world.get_mut::<Transform>(fire).unwrap().position.x = x;
    // What comes out of the two sides, after a quarter of a second.
    let listen = |stage: &mut Stage| {
        let heard = stage.listen(30).split_off(15 * PICTURE);
        [side(&heard, 0), side(&heard, 1)]
    };
    let [left, right] = listen(&mut stage);
    assert!(right > 0.02 && right > left * 1.5, "{left} {right}");
    place(&mut stage, -6.);
    let [left, right] = listen(&mut stage);
    assert!(left > 0.02 && left > right * 1.5, "{left} {right}");
    // So far away that it is not even played.
    place(&mut stage, 60.);
    assert_eq!(listen(&mut stage), [0.; 2]);
    place(&mut stage, 2.);
    assert!(listen(&mut stage)[1] > 0.02);
    stage.world.despawn(fire);
    listen(&mut stage);
    assert_eq!((listen(&mut stage), stage.speaker.going.len()), ([0.; 2], 0));
}

/// One file is enough for any sound of the engine, and several take turns.
#[test]
fn a_file_takes_the_place_of_a_sound_of_the_engine() {
    let mut stage = Stage::new();
    let length = |name: &str, library: &Library| load(name, library, false).unwrap().frames().len();
    for name in ["coin", "step-wood", "fire"] {
        assert!(is_own(name, &stage.library), "{name}");
        stage.file(&format!("sounds/{name}.wav"), wav(48000, &tone(0.5, 440., 0.5)));
        stage.library = Library::new(stage.folder.path().to_owned());
        assert!(!is_own(name, &stage.library), "{name}");
        assert_eq!(length(name, &stage.library), 24000, "{name}");
    }
}

/// A tone behind a wall with a door: nothing is asked without `hearing`, and nothing clicks on the way.
#[test]
fn a_wall_muffles_and_a_door_lets_through() {
    let mut stage = Stage::new();
    stage.file("tone.wav", wav(48000, &tone(2., 2000., 0.5)));
    // From -20 to -0.75 and from 0.75 to 20 along z, with the wall at x = 0.
    stage.wall([0., 1.5, -10.375], [0.4, 3., 19.25]);
    stage.wall([0., 1.5, 10.375], [0.4, 3., 19.25]);
    // Over it lies a roof, so that nothing comes over the top.
    stage.wall([0., 8., 0.], [40., 10., 40.]);
    let source = stage.at(3., 1.5, 10.);
    stage.world.with(source, SoundSource { range: Some(60.), ..SoundSource::new("tone.wav") });
    stage.physics.step(&mut stage.world);
    let place = |stage: &mut Stage, z: f32| {
        stage.ear = Vec3::new(-3., 1.5, z);
        stage.world.get_mut::<Transform>(source).unwrap().position.z = z;
    };
    let level = |stage: &mut Stage, z: f32| {
        place(stage, z);
        loud(&stage.listen(120).split_off(60 * PICTURE))
    };
    let state = |stage: &Stage| {
        let mut hash = agentengine_reflect::StateHash::new();
        stage.physics.hash_state(&mut hash);
        stage.world.hash_state(&mut hash);
        hash.finish()
    };
    let free = level(&mut stage, 10.);
    assert!((level(&mut stage, 0.) / free - 1.).abs() < 0.01, "nobody has asked for walls");
    let sky = stage.world.spawn("sky");
    stage.world.with(sky, Hearing { measure: false, ..Hearing::default() });
    let before = state(&stage);
    let (behind, beside, door) = (level(&mut stage, 10.), level(&mut stage, 2.5), level(&mut stage, 0.));
    eprintln!("a tone of 2 kHz: free {free:.4}, behind {behind:.4}, beside the door {beside:.4}, in it {door:.4}");
    assert!(behind < free * 0.03 && beside > behind * 2. && beside < free * 0.7, "{free} {behind} {beside} {door}");
    assert!((door / free - 1.).abs() < 0.01, "{door} {free}");
    // Walk by the door. A pure tone would show each click.
    let calm = jump(&stage.listen(60));
    let mut walked = Vec::new();
    for step in 0..240 {
        place(&mut stage, 4. - step as f32 / 30.);
        walked.extend(stage.listen(1));
    }
    assert!(jump(&walked) < calm * 1.03, "a click: {} instead of {calm}", jump(&walked));
    place(&mut stage, 10.);
    assert_ne!(before, 0);
    stage.world.get_mut::<Transform>(source).unwrap().position.z = 0.;
    assert_eq!(before, state(&stage), "listening has changed the state");
}

#[test]
fn what_is_left_over_of_the_rays_waits_for_the_next_picture() {
    let mut stage = Stage::new();
    stage.wall([5., 0., 0.], [1., 30., 60.]);
    for i in 0..40 {
        let one = stage.at(10., 0., i as f32 - 20.);
        stage.world.with(one, SoundSource::new("hum"));
    }
    let sky = stage.world.spawn("sky");
    stage.world.with(sky, Hearing { measure: false, rays: 30, ..Hearing::default() });
    stage.physics.step(&mut stage.world);
    let count = Cell::new(0);
    stage.listen(1);
    for _ in 0..60 {
        let before = count.get();
        let Stage { speaker, physics, world, library, wanted, .. } = &mut stage;
        let walls = |from, to, flat| {
            count.set(count.get() + 1);
            physics.wall_between(from, to, flat)
        };
        let ear = Ear::Space(Transform3D::IDENTITY);
        speaker.listen(&Around { world: Some(world), ear, walls: &walls, usual: None }, wanted, library, 1. / 60.);
        // One that was begun is asked to the end.
        assert!(count.get() - before < 30 + 48, "{} rays", count.get() - before);
    }
    let walls: Vec<f32> = stage.speaker.going.iter().map(|one| one.way.wall).collect();
    assert!(
        count.get() > 500 && walls.len() == 40 && walls.iter().all(|wall| *wall > 0.9),
        "{} {walls:?}",
        count.get()
    );
}

/// A short bang in a cave goes on for seconds, and outside of it does not.
#[test]
fn sounds_have_the_echo_of_the_room_around() {
    let mut stage = Stage::new();
    let click: Vec<i16> = (0..480).map(|i| if i % 7 < 3 { 20000 } else { -15000 }).collect();
    stage.file("click.wav", wav(48000, &click));
    let cave = stage.at(0., 0., 0.);
    let own = Room { size: Some(Vec3::new(20., 8., 30.)), kind: Echo::Cave, ..Room::default() };
    let bang = |stage: &mut Stage, ear: Vec3| {
        stage.ear = ear;
        stage.listen(120);
        stage.play(Sound { place: Place::At(ear + Vec3::new(0., 0., -2.)), ..Sound::new("click.wav", ()) });
        // From a fifth of a second to a whole one after it.
        loud(&stage.listen(60).split_off(12 * PICTURE))
    };
    let dry = bang(&mut stage, Vec3::ZERO);
    stage.world.with(cave, own);
    let (inside, outside) = (bang(&mut stage, Vec3::ZERO), bang(&mut stage, Vec3::new(0., 0., 60.)));
    eprintln!("after a bang: {inside:.5} in the cave, {outside:.6} outside, {dry:.6} without it");
    assert_eq!(dry, 0.);
    assert!(inside > 1e-3 && outside < inside * 0.01, "{inside} {outside}");
    // Somebody outside who hears a bang inside hears the cave too, more quietly.
    stage.listen(300);
    stage.play(Sound { place: Place::At(Vec3::ZERO), range: Some(200.), ..Sound::new("click.wav", ()) });
    let through = loud(&stage.listen(60).split_off(12 * PICTURE));
    assert!(through > inside * 0.02 && through < inside, "{through} {inside}");
}

/// Two files that are the opposite of each other: together they are silence, if no sample is out of place.
#[test]
fn layers_run_on_the_same_sample_and_follow_the_heat() {
    let mut stage = Stage::new();
    let calm = tone(3., 4000., 0.4);
    stage.file("music/calm.wav", wav(48000, &calm));
    stage.file("music/fight.wav", wav(48000, &calm.iter().map(|sample| -sample).collect::<Vec<_>>()));
    stage.file(
        "music/forest.toml",
        "tempo = 120\nfade = 0.5\n[layers.calm]\nfile = \"calm.wav\"\n[layers.fight]\nfile = \"fight.wav\"\nheat = [0.2, 1]\n",
    );
    let mut tune = Tune::new("forest".into());
    stage.arrive(&tune);
    let calm = stage.listen(90);
    assert!((loud(&calm) - 0.4 * VOLUME).abs() < 0.002, "{}", loud(&calm));
    tune.heat = 1.;
    stage.tune(Some(&tune), &[]);
    let fades = stage.listen(120);
    let full = stage.listen(180);
    let left = loud(&full) / loud(&calm);
    eprintln!("two opposite layers leave {left:.4}, the largest step is {:.4} and {:.4}", jump(&fades), jump(&calm));
    // What is left is the noise of how files are kept. One sample beside each other they would be at 0.5.
    assert!(left < 0.05, "{left}");
    assert!(jump(&fades) <= jump(&calm) * 1.03, "a click");
    tune.heat = 0.6;
    stage.tune(Some(&tune), &[]);
    stage.listen(120);
    assert!((loud(&stage.listen(60)) / (0.2 * VOLUME) - 1.).abs() < 0.02);
}

/// The new piece begins with a bang on the first beat of the next bar.
#[test]
fn another_piece_begins_with_the_next_bar() {
    let mut stage = Stage::new();
    let bang = |loud: i16| {
        let mut all = vec![0; 48000 * 8];
        all[..40].fill(loud);
        wav(48000, &all)
    };
    stage.file("music/a.wav", bang(20000));
    stage.file("music/b.wav", bang(20000));
    let text = |file: &str| {
        format!(
            "tempo = 100\nbeats = 3\n[layers.all]\nfile = \"{file}\"\n[stingers]\nfound = \"ping.wav\"\n[layers.other]\nfile = \"{file}\"\nheat = [0.5, 1]\n"
        )
    };
    stage.file("music/a.toml", text("a.wav"));
    stage.file("music/b.toml", text("b.wav"));
    stage.file("music/ping.wav", wav(48000, &[20000; 30]));
    let bangs = |heard: &[Frame]| -> Vec<usize> {
        let loud = |i: usize| i == 0 || heard[i - 1][0].abs() < 0.02;
        (0..heard.len()).filter(|i| heard[*i][0].abs() > 0.05 && loud(*i)).collect()
    };
    let a = Tune::new("a".into());
    stage.arrive(&a);
    let mut heard = stage.listen(40);
    // The beat after 0.666 seconds is the third one.
    stage.tune(Some(&a), &["found"]);
    heard.extend(stage.listen(50));
    let b = Tune::new("b".into());
    stage.arrive(&b);
    for _ in 0..100 {
        stage.tune(Some(&b), &[]);
        heard.extend(stage.listen(1));
    }
    // A beat is 0.6 s and a bar 1.8 s.
    let wanted = [0, 28800 * 2, 28800 * 3];
    let found = bangs(&heard);
    assert!(found.len() == 3 && found.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 2), "{found:?}, not {wanted:?}");
    // Silence is wanted, and comes.
    stage.tune(None, &[]);
    stage.listen(200);
    assert!(stage.speaker.band.playing.is_none() && loud(&stage.listen(1)) == 0.);
}

#[test]
fn music_makes_room_for_speech() {
    let mut stage = Stage::new();
    stage.file("music.wav", wav(48000, &tone(2., 200., 0.5)));
    stage.file("word.wav", wav(48000, &tone(1.5, 5000., 0.3)));
    let tune = Tune::new("music.wav".into());
    stage.arrive(&tune);
    // Only the music: the part of what is heard that swings with 200 hertz.
    let music = |heard: &[Frame]| {
        let part = |shift: f32| {
            let wave = |i: usize| (i as f32 / 240. * std::f32::consts::TAU + shift).sin();
            heard.iter().enumerate().map(|(i, f)| f[0] * wave(i)).sum::<f32>() / heard.len() as f32 * 2.
        };
        part(0.).hypot(part(std::f32::consts::FRAC_PI_2))
    };
    let before = music(&stage.listen(60));
    stage.play(Sound { speech: true, ..Sound::new("word.wav", ()) });
    stage.listen(40);
    let under = music(&stage.listen(30));
    stage.listen(300);
    let after = music(&stage.listen(60));
    eprintln!("music {before:.4}, under speech {under:.4}, after it {after:.4}");
    assert!(under < before * 0.5 && (after / before - 1.).abs() < 0.02, "{before} {under} {after}");
    // The player wants no music at all.
    stage.wanted.music = 0.;
    stage.listen(60);
    assert_eq!(music(&stage.listen(60)), 0.);
}

#[test]
fn music_of_the_scene_wins_over_that_of_the_code() {
    let stage = Stage::new();
    let mut world = World::new();
    let sky = world.spawn("sky");
    world.with(sky, Music { heat: 0.4, ..Music::new("forest") });
    let mut now = super::super::Now::default();
    let mut ask = |world: &World, music: Option<&Option<String>>, heat| {
        let asked = super::super::Asked { music, heat, stingers: &[] };
        now.hear(Some(world), agentengine_core::Tick(1), Vec::new(), asked, &stage.library);
        now.tune.as_ref().map(|tune| (tune.name.clone(), tune.heat))
    };
    let theme = Some("theme.ogg".to_owned());
    assert_eq!(ask(&world, Some(&theme), Some(0.9)), Some(("forest".into(), 0.4)));
    world.remove::<Music>(sky);
    assert_eq!(ask(&world, None, None), Some(("theme.ogg".into(), 0.9)));
    assert_eq!(ask(&world, Some(&None), None), None);
}
