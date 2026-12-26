use super::*;
use crate::closeup::Closeup;
use crate::prelude::*;
use agentengine_sprite::Shape2;

/// A box that hops from tick 10 to 30, a post that stands, and a clock over them that never does.
#[derive(Clone, Reflect)]
struct Court {
    world: World,
    ticks: u64,
    open: bool,
}
impl Game for Court {
    const NAME: &str = "court";
    type Command = bool;
    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.world();
        let (hero, post, eye) = (world.spawn("hero"), world.spawn("post"), world.spawn("eye"));
        if start.scene.as_deref() == Some("flat") {
            let place = |x: f32| Transform2::at(Vec2::new(x, 0.));
            world.with(hero, place(-2.)).with(hero, Shape2 { fill: Color::rgb(0.9, 0.2, 0.2), ..Default::default() });
            world.with(post, place(3.)).with(post, Shape2::default());
            world.with(eye, Transform2::default()).with(eye, Camera2 { height: 9., ..Default::default() });
        } else {
            world.with(hero, Transform::at(Vec3::new(-2., 0., 0.))).with(hero, Mesh::cube(1.));
            world.with(post, Transform::at(Vec3::new(3., 0., 0.))).with(post, Mesh::cube(1.));
            world.with(eye, Transform::at(Vec3::new(0., 0., 10.))).with(eye, Camera::fov(50.));
        }
        Ok(Self { world, ticks: 0, open: false })
    }
    fn scenes() -> Vec<String> {
        vec!["flat".into()]
    }
    fn step(&mut self, step: &mut Step<bool>) {
        self.open = step.commands.last().copied().unwrap_or(self.open);
        self.ticks += 1;
        let part = (self.ticks as f32 - 10.).clamp(0., 20.) / 20.;
        let high = 6. * part * (1. - part);
        let Some(hero) = self.world.find("hero") else { return };
        if let Some(place) = self.world.get_mut::<Transform>(hero) {
            place.position.y = high;
        }
        if let Some(place) = self.world.get_mut::<Transform2>(hero) {
            place.position.y = high;
        }
    }
    fn ui(&self, ui: &mut Ui, _: &mut Vec<bool>) {
        ui.anchor(Anchor::TopLeft).id("clock").panel(|ui| {
            ui.title(format!("{}", self.ticks));
        });
        if self.open {
            ui.anchor(Anchor::BottomRight).id("page").panel(|ui| {
                let _ = ui.button("Go on");
            });
        }
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
}

fn host(scene: Option<&str>) -> (tempfile::TempDir, Host<Court>) {
    let root = tempfile::tempdir().unwrap();
    let mut host = Host::new(Session::<Court>::new(1, None, root.path().into()).unwrap());
    if scene.is_some() {
        host.session.restart(scene).unwrap();
    }
    host.size = [640, 360];
    (root, host)
}

#[test]
fn a_strip_shows_what_moves_and_leaves_the_game_alone() {
    for scene in [None, Some("flat")] {
        let ((_a, mut host), (_b, mut other)) = (self::host(scene), self::host(scene));
        host.film(Filming::default()).unwrap();
        for _ in 0..40 {
            host.step();
            other.step();
        }
        let strip = host.filmed().unwrap();
        assert_eq!(host.session.hash(), other.session.hash());
        assert_eq!(strip.ticks, 40);
        let ticks: Vec<u64> = strip.frames.iter().map(|(tick, _)| *tick).collect();
        assert!((6..=FRAMES).contains(&ticks.len()), "{ticks:?}");
        assert_eq!(ticks[0], 0);
        // While nothing but the clock goes on, one picture is enough.
        assert!(ticks[1..].iter().all(|tick| (10..=31).contains(tick)), "{ticks:?}");
        // It is around the hop, and neither the clock nor the post is there.
        let [x, y, w, h] = strip.crop.unwrap();
        assert!(x > 60 && x + w < 420 && y > 40 && w * h < 640 * 360 / 5, "{scene:?} {:?}", strip.crop);

        // The hero on his own, and these ticks only.
        let filming = Filming { around: Some("hero".into()), pick: Pick::At(vec![41, 45, 99]), ..Default::default() };
        host.film(filming).unwrap();
        (0..9).for_each(|_| host.step());
        let strip = host.filmed().unwrap();
        assert_eq!((strip.frames, strip.shows.as_str()), (vec![(41, 1), (45, 5)], "around hero"));
        assert!(strip.note.contains("99"), "{}", strip.note);

        // Nothing moves but the clock, and in the end not even that is asked for.
        host.film(Filming { whole: true, ..Default::default() }).unwrap();
        (0..9).for_each(|_| host.step());
        let strip = host.filmed().unwrap();
        assert_eq!((strip.frames.len(), strip.crop), (1, None));
        assert!(host.filmed().unwrap_err().cause.contains("nobody"));
        let nobody = Filming { around: Some("hera".into()), ..Default::default() };
        assert!(host.film(nobody).unwrap_err().fix.contains("`hero`"));
    }
}

/// A film and the passes say where the camera stands that they have found a place for, as a picture does.
#[test]
fn whoever_looks_for_a_place_tells_it() {
    let (root, mut host) = host(None);
    let file = root.path().join("a.png");
    let file = file.to_str().unwrap();
    // The post is far too large for this lens to have nothing before it.
    let view = json!({"frame": "hero", "size": "close"});
    let shot = Shot { sight: Sight::parse(&view, host.session.world()).unwrap(), ..Shot::new([640, 360]) };
    let wanted = host.compose(&shot).unwrap().framed.unwrap().told;
    assert!(wanted["text"].as_str().unwrap().contains("camera = {"));
    host.film_verb(&json!({"start": true, "view": view})).unwrap();
    (0..12).for_each(|_| host.step());
    assert_eq!(host.film_verb(&json!({"file": file})).unwrap()["frame"], wanted);
    host.film_verb(&json!({"start": true})).unwrap();
    host.step();
    assert!(host.film_verb(&json!({"file": file})).unwrap()["frame"].is_null());

    let ask = |view: &Value| json!({"file": file, "view": view, "passes": ["depth"]});
    let now = host.compose(&shot).unwrap().framed.unwrap().told;
    assert_eq!(host.passes_verb(&ask(&view)).unwrap()["frame"], now);
    // Of an older picture nothing is told.
    assert!(host.framed.is_none());
    host.compose(&shot).unwrap();
    assert!(host.passes_verb(&ask(&Value::Null)).unwrap()["frame"].is_null());
}

/// Each tick has another grain, and nothing moves for that.
#[test]
fn grain_is_no_movement() {
    let film = |grain| {
        let (_root, mut host) = host(None);
        let world = &mut host.session.state.game.world;
        let sky = world.spawn("sky");
        world.with(sky, Sky { tone: Some(crate::Tone::Agx), grain, ..Default::default() });
        host.film(Filming::default()).unwrap();
        (0..40).for_each(|_| host.step());
        let hop = host.filmed().unwrap();
        host.film(Filming { whole: true, ..Default::default() }).unwrap();
        (0..40).for_each(|_| host.step());
        let rest = host.filmed().unwrap();
        assert_eq!((rest.frames.len(), rest.note.as_str()), (1, "nothing there changes"));
        (hop.shows, hop.crop, hop.frames, rest.picture.rgba)
    };
    let (plain, film) = (film(0.), film(0.5));
    assert_eq!((&plain.0, plain.1, &plain.2), (&film.0, film.1, &film.2));
    assert!(plain.3 != film.3, "what the strip shows has it");
}

#[test]
fn a_page_that_opens_is_what_happens() {
    let (_root, mut host) = host(None);
    host.film(Filming::default()).unwrap();
    for tick in 0..24 {
        if tick == 6 {
            host.session.send(true);
        }
        host.step();
    }
    // The page is at the lower right.
    let [x, y, w, h] = host.filmed().unwrap().crop.unwrap_or([0, 0, 640, 360]);
    assert!(x + w > 600 && y + h > 320, "{:?}", [x, y, w, h]);
}

#[test]
fn a_part_is_the_same_as_there_only_larger() {
    for scene in [None, Some("flat")] {
        let (_root, mut host) = host(scene);
        let shot = Shot { overlays: vec!["names".into()], ..Shot::new([640, 360]) };
        let whole = host.take(&shot).unwrap();
        let crop = [150., 90., 200., 150.];
        let part = Closeup { crop: Some(crop), zoom: Some(1.), ..Default::default() };
        let part = host.close_up(shot.clone(), &part).unwrap();
        let seen = host.take(&part).unwrap();
        assert_eq!((seen.width, seen.height), (200, 150));
        let mut others = 0;
        for (y, row) in seen.rgba.chunks_exact(4 * 200).enumerate() {
            let from = 4 * ((90 + y) * 640 + 150);
            let there = &whole.rgba[from..from + 4 * 200];
            others += row.iter().zip(there).filter(|(a, b)| a.abs_diff(**b) > 16).count();
        }
        assert!(others < 200 * 150 * 4 / 100, "{scene:?}: {others}");

        // Around the hero it is large, and he is in the middle.
        let around = |name: &str| Closeup { around: Some(name.into()), ..Default::default() };
        let near = host.close_up(shot.clone(), &around("hero")).unwrap();
        let place = near.part.unwrap();
        assert!(place.zoom > 3. && place.size.iter().all(|side| (500..=1100).contains(side)), "{place:?}");
        let near = host.take(&near).unwrap();
        assert_eq!([near.width, near.height], place.size);
        let middle = 4 * (near.height / 2 * near.width + near.width / 2) as usize;
        assert!(near.rgba[middle..middle + 3].iter().zip(&near.rgba[..3]).any(|(a, b)| a.abs_diff(*b) > 9));

        let mut fails = |closeup: Closeup| host.close_up(shot.clone(), &closeup).unwrap_err().to_string();
        assert!(fails(around("hera")).contains("`hero`"));
        assert!(fails(Closeup { crop: Some([900., 0., 10., 10.]), ..Default::default() }).contains("640x360"));
        assert!(fails(Closeup { zoom: Some(0.5), ..around("hero") }).contains("from 1 to"));
    }
}

#[test]
fn the_moments_have_the_same_change_between_them() {
    // Nothing, then a blow, then something slow.
    let steps = [0., 0., 0., 0.4, 0.4, 0.4, 0., 0., 0.1, 0.1, 0.1, 0.1, 0.];
    assert_eq!(choose(&steps, 5), [0, 4, 5, 6, 12]);
    assert_eq!(choose(&steps, 1), [0]);
    assert_eq!(choose(&[0.; 9], 5), [0]);
    assert_eq!(choose(&[], 5), [0]);
}

#[test]
fn a_strip_is_as_large_as_it_has_to_be() {
    for count in 1..=MOST {
        for shape in [[100., 100.], [300., 160.], [90., 400.], [1280., 720.]] {
            let size = grid(count, shape).size(count, GAP, LABEL);
            let tokens = agentengine_core::sheet::tokens(size);
            assert!(tokens <= 4784 && size[0].max(size[1]) <= 2576, "{count} {shape:?}: {size:?}");
            assert!(count > 12 || tokens < 3700, "{count} {shape:?}: {tokens} tokens");
        }
    }
}
