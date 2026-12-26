mod common;
use agentengine_core::{Aabb, Basis, Fault, Result, Transform3D, Vec2, Vec3};
use agentengine_gpu::{Graph, wgpu::*};
use agentengine_particles::*;
use agentengine_render::library::{Glass, Unshaded, cuboid};
use agentengine_render::{Air, Focus, LampQuality, LampShadow, Light, Material, Node, Range, Target, Tone};
use agentengine_testkit::Image;
use agentengine_world::{Entity, Transform, Transform2, World};
use common::{Stage, difference, pixels};

const SMALL: [u32; 2] = [160, 120];

fn effect(text: &str) -> Effect {
    read("test.toml", text).unwrap_or_else(|faults| panic!("{faults:#?}"))
}
/// A stage, particles with this effect as `it`, and a world with one emitter of it.
fn setup(text: &str, position: [f32; 3]) -> Result<(Stage, Particles, World, Entity)> {
    let stage = Stage::new(SMALL, 1)?;
    let mut particles = Particles::new(&stage.gpu, 60)?;
    particles.for_scene(&stage.gpu, &stage.renderer, 1)?;
    particles.add("it", effect(text));
    let mut world = World::new();
    let entity = world.spawn("it");
    world.insert(entity, Transform::at(Vec3::from(position)));
    world.insert(entity, Emitter::new("it", 0));
    Ok((stage, particles, world, entity))
}
fn alive(particles: &mut Particles, stage: &Stage) -> Result<u32> {
    Ok(particles.report(&stage.gpu)?.iter().map(|r| r.alive).sum())
}
fn inside(outer: &Aabb, inner: &Aabb) -> bool {
    let (a, b) = (outer.position, outer.position + outer.size);
    let (c, d) = (inner.position, inner.position + inner.size);
    (0..3).all(|i| a[i] <= c[i] + 1e-3 && b[i] >= d[i] - 1e-3)
}

/// It uses everything that must repeat: swirls, bounces, tails, bands, children of children and an unfinished tick.
const EVERYTHING: &str = r#"
duration = 1.5
warm_up = 0.7
[emitters.rockets]
rate = 7
burst = 3
lifetime = [0.4, 0.7]
speed = [2, 3]
spread = 30
gravity = 4
size = 0.1
trail = { seconds = 0.3 }
[emitters.stars]
after = { emitter = "rockets", count = 30, inherit = 0.3 }
speed = [0.5, 2]
lifetime = [0.3, 0.9]
gravity = 9.8
drag = 1
size = 0.06
turbulence = { strength = 1, size = 0.4 }
collide = { planes = [{}], bounce = 0.5 }
[emitters.dust]
after = { emitter = "stars", on = "Hit", chance = 0.7 }
lifetime = 0.5
speed = 0.1
size = { value = 0.3, over_life = [0.2, 1] }
color = "gray"
[emitters.band]
rate = 40
draw = { ribbon = {} }
lifetime = 0.8
speed = 1.5
direction = [1, 0.3, 0]
orbit = { turn = 200 }
attractors = [{ position = [0, 1, 0], strength = 3 }]
"#;

#[test]
fn a_tick_always_gives_the_same_picture() -> Result<()> {
    let (mut stage, mut particles, world, _) = setup(EVERYTHING, [0., 0.2, 0.])?;
    stage.look([0., 1.2, 5.], [0., 0.8, 0.]);
    let mut played = Vec::new();
    for tick in 1..=130 {
        particles.follow(&world, tick);
        if tick % 3 == 0 {
            particles.update(&stage.gpu)?;
        }
        if [40, 90, 130].contains(&tick) {
            played.push((tick, stage.draw(&mut particles)?));
        }
    }
    assert!(difference(&played[0].1, &played[1].1) > 1000);
    // Backwards, forwards, and in new particles.
    for (tick, picture) in played.iter().rev().chain(&played) {
        particles.seek(&world, *tick);
        assert_eq!(difference(&stage.draw(&mut particles)?, picture), 0, "tick {tick}");
    }
    let mut others = Particles::new(&stage.gpu, 60)?;
    others.for_scene(&stage.gpu, &stage.renderer, 1)?;
    others.add("it", effect(EVERYTHING));
    others.follow(&world, 90);
    assert_eq!(difference(&stage.draw(&mut others)?, &played[1].1), 0);
    // Between two ticks everything is somewhere else.
    others.set_weight(0.5);
    let between = stage.draw(&mut others)?;
    others.set_weight(1.);
    assert!(difference(&between, &played[1].1) > 500);
    // Another seed is another picture.
    let mut world = world;
    let entity = world.find("it").expect("it is there");
    world.insert(entity, Emitter::new("it", 0).seed(5));
    others.seek(&world, 90);
    assert!(difference(&stage.draw(&mut others)?, &played[1].1) > 1000);
    Ok(())
}

#[test]
fn every_shape_puts_particles_where_it_says() -> Result<()> {
    // The shape, then half of the box that it should fill, and where the middle of that is.
    let shapes = [
        ("\"Point\"", [0., 0., 0.], [0., 0., 0.]),
        ("{ sphere = { radius = 1.5 } }", [1.5, 1.5, 1.5], [0., 0., 0.]),
        ("{ sphere = { radius = 1.5, shell = true } }", [1.5, 1.5, 1.5], [0., 0., 0.]),
        ("{ box = { size = [2, 1, 3] } }", [1., 0.5, 1.5], [0., 0., 0.]),
        ("{ box = { size = [2, 1, 3], shell = true } }", [1., 0.5, 1.5], [0., 0., 0.]),
        ("{ disc = { radius = 1, hole = 0.5 } }", [1., 0., 1.], [0., 0., 0.]),
        ("{ line = { length = 3 } }", [1.5, 0., 0.], [0., 0., 0.]),
        ("{ cone = { angle = 45, radius = 0.5, length = 1 } }", [1.2, 0.5, 1.2], [0., 0.5, 0.]),
        ("{ mesh = { name = \"cube\" } }", [0.5, 0.5, 0.5], [0., 0., 0.]),
    ];
    let (stage, mut particles, mut world, entity) = setup("[emitters.a]\nrate = 1", [5., 2., -3.])?;
    for (shape, half, middle) in shapes {
        let text = format!("[emitters.a]\nburst = 4000\nspeed = 0\nsize = 0.01\nlifetime = 9\nshape = {shape}");
        particles.add("it", effect(&text));
        for scale in [1., 2.] {
            world.insert(entity, Emitter::new("it", 0).scale(scale));
            particles.seek(&world, 1);
            let report = particles.report(&stage.gpu)?.remove(0);
            let bounds = report.bounds.expect("they are alive");
            assert_eq!(report.alive, 4000, "{shape}");
            assert!(inside(&report.reach, &bounds), "{shape}: {:?} is not in {:?}", bounds, report.reach);
            for i in 0..3 {
                let center = [5., 2., -3.][i] + middle[i] * scale;
                let (low, high) = (bounds.position[i], bounds.position[i] + bounds.size[i]);
                let error = (low - center + half[i] * scale).abs().max((high - center - half[i] * scale).abs());
                assert!(error < 0.12 * scale, "{shape} on axis {i}: {low} to {high}");
            }
        }
    }
    Ok(())
}

#[test]
fn nothing_leaves_the_space_that_was_reserved() -> Result<()> {
    let effects = [
        EVERYTHING.to_string(),
        "[emitters.a]\nrate = 200\nlifetime = [1, 3]\nspeed = [0, 4]\ngravity = 9.8\ndrag = 2\nwind = [5, 0, 1]".into(),
        "[emitters.a]\nrate = 200\nlifetime = 2\nspeed = 1\nlocal = true\norbit = { turn = 300, outwards = 1 }".into(),
        "[emitters.a]\nper_metre = 30\nlifetime = 1\nspeed = 1\ninherit = 0.5\nvelocity = [0, 2, 0]".into(),
        "[emitters.a]\nrate = 100\nlifetime = 2\nturbulence = { strength = 3, size = 0.5 }\n\
         attractors = [{ position = [1, 0, 0], strength = -9 }]"
            .into(),
    ];
    let (stage, mut particles, mut world, entity) = setup(EVERYTHING, [0.; 3])?;
    for (i, text) in effects.iter().enumerate() {
        particles.add("it", effect(text));
        particles.clear();
        let mut most = 0;
        for tick in 1..150 {
            let t = tick as f32 / 60.;
            let place = Transform {
                position: Vec3::new(t * 6., (t * 4.).sin(), 0.),
                rotation: agentengine_core::Quat::from_axis_angle(Vec3::UP, f64::from(t) * 3.),
                scale: Vec3::splat(1.5),
            };
            world.insert(entity, place);
            particles.follow(&world, tick);
            if tick % 21 == 0 {
                for report in particles.report(&stage.gpu)? {
                    most = most.max(report.alive);
                    if let Some(bounds) = report.bounds {
                        let reach = report.reach;
                        assert!(inside(&reach, &bounds), "effect {i} at {tick}: {bounds:?} is not in {reach:?}");
                    }
                }
            }
        }
        assert!(most > 20, "effect {i} has {most} particles");
    }
    Ok(())
}

#[test]
fn a_changed_file_goes_on_where_the_old_one_was() -> Result<()> {
    let text = "duration = 2\n[emitters.a]\nrate = 50\nlifetime = 1\ncolor = \"red\"\nsize = 0.4\nalpha = 1";
    let (mut stage, mut particles, world, _) = setup(text, [0.; 3])?;
    stage.look([0., 0.5, 5.], [0., 0.5, 0.]);
    particles.follow(&world, 200);
    let red = stage.draw(&mut particles)?;
    let before = alive(&mut particles, &stage)?;
    assert_eq!(before, 50);
    particles.read("it", "it.toml", &text.replace("red", "blue")).expect("it is right");
    let blue = stage.draw(&mut particles)?;
    assert_eq!(alive(&mut particles, &stage)?, before);
    // The same picture in the other colour.
    let sum = |image: &Image, channel: usize| -> u64 {
        image.rgba.iter().skip(channel).step_by(4).map(|v| u64::from(*v)).sum()
    };
    assert!(sum(&red, 0) > sum(&blue, 0) + 10000 && sum(&blue, 2) > sum(&red, 2) + 10000);
    // Mistakes leave the old one in place, and say where they are.
    let faults = particles.read("it", "it.toml", &text.replace("lifetime", "livetime")).expect_err("a wrong key");
    assert_eq!((faults[0].file.as_str(), faults[0].line), ("it.toml", 4));
    assert!(faults[0].to_string().contains("did you mean `lifetime`"), "{}", faults[0]);
    assert_eq!(difference(&stage.draw(&mut particles)?, &blue), 0);
    Ok(())
}

#[test]
fn particles_are_part_of_the_scene() -> Result<()> {
    let text = "[emitters.a]\nburst = 1\nspeed = 0\nlifetime = 100\nsize = 2\nalpha = 1\ntexture = \"square\"\n\
                soft = 0\ncolor = \"red\"";
    let (mut stage, mut particles, world, _) = setup(text, [0.; 3])?;
    stage.look([0., 0., 6.], [0.; 3]);
    particles.follow(&world, 2);
    let middle = |image: &Image| -> [u8; 3] {
        let at = ((SMALL[1] / 2 * SMALL[0] + SMALL[0] / 2) * 4) as usize;
        [image.rgba[at], image.rgba[at + 1], image.rgba[at + 2]]
    };
    let red = middle(&stage.draw(&mut particles)?);
    assert!(red[0] > 240 && red[1] < 10, "{red:?}");
    // Blue glass before it and behind it. The order in the scene does not matter, only the distance.
    let blue = Material::new(Glass {
        albedo: agentengine_core::Color::from([0., 0., 1., 0.5]),
        unshaded: true,
        ..Default::default()
    });
    let glass = stage.scene.add(Node::from(cuboid(Vec3::new(3., 3., 0.1))?).material(blue));
    stage.scene[glass].transform.origin = Vec3::new(0., 0., 1.5);
    let before = middle(&stage.draw(&mut particles)?);
    stage.scene[glass].transform.origin = Vec3::new(0., 0., -1.5);
    let behind = middle(&stage.draw(&mut particles)?);
    assert!(before[2] > 100 && before[0] < 200, "{before:?}");
    assert_eq!(behind, red);
    // Something solid hides it, and half of it where it goes through the middle.
    let wall = stage.block([0., 0., 1.], [0.6, 0.6, 0.1], [0., 1., 0., 1.])?;
    assert!(middle(&stage.draw(&mut particles)?)[0] < 100);
    stage.scene[wall].visible = false;
    assert_eq!(middle(&stage.draw(&mut particles)?), red);
    // Fog covers it like a solid thing of the same colour at the same distance.
    let mut fog = agentengine_render::Fog { density: 0.5, end: 10., ..Default::default() };
    fog.color = agentengine_core::Color::from([0., 1., 0., 1.]);
    stage.view.environment.fog = Some(fog);
    let foggy = middle(&stage.draw(&mut particles)?);
    let paint = Material::new(Unshaded { albedo: agentengine_core::Color::RED });
    let solid = stage.scene.add(Node::from(cuboid(Vec3::new(1., 1., 0.01))?).material(paint));
    stage.scene[solid].transform.origin = Vec3::new(0., 0., 0.01);
    let same = middle(&stage.draw(&mut particles)?);
    assert!(foggy[1] > 100 && (0..3).all(|i| foggy[i].abs_diff(same[i]) < 4), "{foggy:?} and {same:?}");
    Ok(())
}

#[test]
fn near_particles_cover_far_ones() -> Result<()> {
    // Young ones are red, and 6 metres further on they are old and blue. All 1200 cover the whole middle.
    let text = "[emitters.a]\nrate = 600\nlifetime = 2\nspeed = 3\ndirection = [0, 0, -1]\nsize = 1\nalpha = 1\n\
                color = [[0, \"red\"], [1, \"blue\"]]\ntexture = \"square\"\nsoft = 0";
    let (mut stage, mut particles, world, _) = setup(text, [0.; 3])?;
    particles.follow(&world, 200);
    for (eye, near) in [(4., 0), (-10., 2)] {
        stage.look([0., 0., eye], [0., 0., -3.]);
        let image = stage.draw(&mut particles)?;
        let at = ((SMALL[1] / 2 * SMALL[0] + SMALL[0] / 2) * 4) as usize;
        assert!(image.rgba[at + near] > 240 && image.rgba[at + 2 - near] < 15, "{:?}", &image.rgba[at..at + 3]);
    }
    Ok(())
}

#[test]
fn lamps_light_what_is_lit() -> Result<()> {
    let text =
        "[emitters.a]\nburst = 20\nspeed = 0\nlifetime = 9\nsize = 2\nalpha = 1\nlit = true\ntexture = \"smoke\"";
    let (mut stage, mut particles, world, _) = setup(text, [0.; 3])?;
    stage.view.environment.ambient_energy = 0.;
    stage.look([0., 0., 6.], [0.; 3]);
    particles.follow(&world, 2);
    let bright = |image: &Image| image.rgba.chunks_exact(4).map(|p| u64::from(p[0])).sum::<u64>();
    let dark = bright(&stage.draw(&mut particles)?);
    let lamp = stage.scene.add(Node::from(Light { energy: 4., range: 5., ..Default::default() }));
    stage.scene[lamp].transform.origin = Vec3::new(0., 1., 2.);
    let lit = bright(&stage.draw(&mut particles)?);
    assert!(lit > dark * 2, "{lit} and {dark}");
    // Too far away to reach them.
    stage.scene[lamp].transform.origin = Vec3::new(0., 30., 2.);
    assert_eq!(bright(&stage.draw(&mut particles)?), dark);
    Ok(())
}

#[test]
fn many_lamps_and_their_shadows_reach_particles() -> Result<()> {
    let text =
        "[emitters.a]\nburst = 20\nspeed = 0\nlifetime = 9\nsize = 1\nalpha = 1\nlit = true\ntexture = \"smoke\"";
    let (mut stage, mut particles, world, _) = setup(text, [0.; 3])?;
    stage.view.environment.ambient_energy = 0.;
    stage.look([0., 0., 6.], [0.; 3]);
    particles.follow(&world, 2);
    let bright = |image: &Image| image.rgba.chunks_exact(4).map(|p| u64::from(p[0])).sum::<u64>();
    let dark = bright(&stage.draw(&mut particles)?);
    // The one that matters comes after the 32 that a picture without a grid can have.
    stage.renderer.set_lamp_quality(LampQuality { lamps: 64, ..Default::default() });
    let lamp = |x: f32| {
        let at = Transform3D::new(Basis::IDENTITY, Vec3::new(x, 2., 0.));
        Node::from(Light { energy: 4., range: 5., ..Default::default() }).at(at)
    };
    for i in 0..40 {
        stage.scene.add(lamp(30. + i as f32));
    }
    assert_eq!(bright(&stage.draw(&mut particles)?), dark);
    let last = stage.scene.add(lamp(0.));
    let lit = bright(&stage.draw(&mut particles)?);
    assert!(lit > dark + dark / 5, "{lit} and {dark}");
    // A shadow without anything in the way changes nothing, and a lid takes the light away.
    stage.scene[last].casts = Some(LampShadow::default());
    let open = bright(&stage.draw(&mut particles)?);
    assert!(open.abs_diff(lit) < lit / 50, "{open} and {lit}");
    stage.block([0., 1.2, 0.], [3., 0.05, 3.], [0., 0., 0., 1.])?;
    let shut = bright(&stage.draw(&mut particles)?);
    assert!(shut < dark + (lit - dark) / 10, "{shut}, {lit} and {dark}");
    Ok(())
}

#[test]
fn after_loading_nothing_compiles() -> Result<()> {
    let (mut stage, mut particles, mut world, _) = setup(EVERYTHING, [0.; 3])?;
    stage.look([0., 1., 8.], [0., 1., 0.]);
    stage.block([0., -0.5, 0.], [9., 1., 9.], [0.3, 0.3, 0.3, 1.])?;
    particles.set_halves(true);
    particles.for_scene(&stage.gpu, &stage.renderer, 1)?;
    stage.draw(&mut particles)?;
    particles.finish_loading();
    stage.renderer.finish_loading();
    let made = stage.gpu.pipelines_made();
    let names: Vec<_> = particles.names().map(String::from).collect();
    for (i, name) in names.iter().enumerate() {
        play(&mut world, name, Vec3::new(i as f32 * 0.4 - 3., 0.5, 0.), 0);
    }
    for tick in [3, 9, 40, 41] {
        particles.follow(&world, tick);
        stage.draw(&mut particles)?;
    }
    assert_eq!(stage.gpu.pipelines_made(), made);
    assert!(particles.problems().is_empty(), "{:?}", particles.problems());
    // Another number of samples was never prepared.
    let mut other = Stage::new(SMALL, 4)?;
    let mut wrong = Particles::new(&other.gpu, 60)?;
    wrong.finish_loading();
    let fault = other.draw(&mut wrong).expect_err("it has no pipelines");
    assert!(fault.to_string().contains("for_scene"), "{fault}");
    // Each kind of view has a call of its own, and only that one helps.
    for (part, call) in [("focus", "for_focus"), ("air", "for_air"), ("light", "for_light")] {
        let mut stage = Stage::new(SMALL, 1)?;
        let mut particles = Particles::new(&stage.gpu, 60)?;
        particles.for_scene(&stage.gpu, &stage.renderer, 1)?;
        particles.finish_loading();
        let environment = &mut stage.view.environment;
        match part {
            "focus" => environment.focus = Some(Focus::default()),
            "air" => environment.air = Some(Air::default()),
            _ => environment.range = Range::Scene { tone: Tone::Neutral, exposure: 0. },
        }
        let fault = stage.draw(&mut particles).expect_err(part);
        assert!(fault.fix.contains(call) && !fault.fix.contains("for_flat"), "{part}: {fault}");
    }
    Ok(())
}

#[test]
fn particles_outlive_their_entity() -> Result<()> {
    let text = "[emitters.a]\nrate = 60\nlifetime = 1\nspeed = 0";
    let (stage, mut particles, mut world, entity) = setup(text, [0.; 3])?;
    particles.follow(&world, 120);
    assert_eq!(alive(&mut particles, &stage)?, 60);
    world.despawn(entity);
    for (tick, expected) in [(121, 59), (150, 30), (179, 1), (181, 0), (190, 0)] {
        particles.follow(&world, tick);
        let alive = alive(&mut particles, &stage)?;
        assert!(alive.abs_diff(expected) <= 1, "{alive} at {tick}");
    }
    assert_eq!(particles.places(), 0);
    // An emitter that is off or stopped does the same, and goes on when it is on again.
    let entity = world.spawn("again");
    world.insert(entity, Transform::default());
    world.insert(entity, Emitter::new("it", 190));
    particles.follow(&world, 301);
    world.get_mut::<Emitter>(entity).expect("it is there").on = false;
    particles.follow(&world, 302);
    particles.follow(&world, 331);
    assert!(alive(&mut particles, &stage)?.abs_diff(30) <= 1);
    particles.follow(&world, 500);
    let report = particles.report(&stage.gpu)?.remove(0);
    assert!(report.alive == 0 && report.warning.expect("why").contains("it is off"));
    world.get_mut::<Emitter>(entity).expect("it is there").on = true;
    particles.follow(&world, 501);
    particles.follow(&world, 530);
    assert!(alive(&mut particles, &stage)?.abs_diff(30) <= 1);
    world.get_mut::<Emitter>(entity).expect("it is there").burst(530, 100);
    particles.follow(&world, 531);
    assert!(alive(&mut particles, &stage)?.abs_diff(131) <= 1);
    Ok(())
}

#[test]
fn far_from_the_origin_it_looks_the_same() -> Result<()> {
    let text = "[emitters.a]\nrate = 60\nlifetime = 1\nsize = 0.3\nturbulence = { strength = 1 }\n\
                collide = { planes = [{ point = [0, -0.2, 0] }] }\ngravity = 1";
    let mut pictures = Vec::new();
    for x in [0., 65536.] {
        let (mut stage, mut particles, world, _) = setup(text, [x, 0., 0.])?;
        stage.look([x, 0.5, 4.], [x, 0.5, 0.]);
        particles.follow(&world, 100);
        pictures.push(stage.draw(&mut particles)?);
        assert_eq!(alive(&mut particles, &stage)?, 60);
    }
    // Two smooth pictures of the same particles: the swirls are other ones there.
    let lit = |image: &Image| image.rgba.chunks_exact(4).filter(|p| p[0] > 60).count();
    let (a, b) = (lit(&pictures[0]), lit(&pictures[1]));
    assert!(a > 500 && a.abs_diff(b) < a / 2, "{a} and {b}");
    // On the way there nothing jumps.
    let (stage, mut particles, mut world, entity) = setup("[emitters.a]\nrate = 60\nlifetime = 1\nspeed = 0", [0.; 3])?;
    for tick in 1..=120 {
        world.insert(entity, Transform::at(Vec3::new(tick as f32 * 100., 0., 0.)));
        particles.follow(&world, tick);
        particles.update(&stage.gpu)?;
    }
    let bounds = particles.report(&stage.gpu)?.remove(0).bounds.expect("they are alive");
    assert!((bounds.size.x - 6000.).abs() < 200. && (bounds.position.x - 6000.).abs() < 200., "{bounds:?}");
    Ok(())
}

#[test]
fn a_report_says_why_nothing_is_seen() -> Result<()> {
    let text = "[emitters.a]\nrate = 60\nlifetime = 1\nspeed = 0\nsize = 1\n\
                [emitters.b]\nrate = 1000\nlifetime = 2\nlimit = 100\n\
                [emitters.c]\nafter = { emitter = \"a\", on = \"Birth\", count = 8 }\nlifetime = 2\nlimit = 64";
    let (mut stage, mut particles, mut world, entity) = setup(text, [0.; 3])?;
    stage.look([0., 0., 5.], [0.; 3]);
    particles.follow(&world, 120);
    stage.draw(&mut particles)?;
    let reports = particles.report(&stage.gpu)?;
    let (a, b) = (&reports[0], &reports[1]);
    assert_eq!((a.emitter.as_str(), a.alive, a.spawned, a.warning.as_ref()), ("a", 60, 120, None));
    assert_eq!(a.in_picture, 60);
    // A soft disc of one metre, which is about a fifth of the height, sixty times.
    assert!(a.coverage > 0.01 && a.coverage < 0.1 && a.overdraw > 20., "{a:?}");
    assert!(b.alive <= 100 && b.warning.as_ref().is_some_and(|w| w.contains("raise `limit`")), "{b:?}");
    assert!(reports[2].warning.as_ref().is_some_and(|w| w.contains("`after.count`")), "{}", reports[2]);
    let mut why = |world: &World, stage: &mut Stage| -> Result<String> {
        particles.seek(world, 120);
        stage.draw(&mut particles)?;
        Ok(particles.report(&stage.gpu)?.remove(0).warning.unwrap_or_default())
    };
    stage.look([0., 0., 5.], [0., 0., 10.]);
    assert!(why(&world, &mut stage)?.contains("behind the camera"));
    stage.look([0., 0., 5.], [0., 9., 0.]);
    assert!(why(&world, &mut stage)?.contains("outside of the picture"));
    let mut said = |change: fn(&mut Emitter)| -> Result<String> {
        let mut emitter = Emitter::new("it", 0);
        change(&mut emitter);
        world.insert(entity, emitter);
        why(&world, &mut stage)
    };
    assert!(said(|e| e.scale = 0.)?.contains("size is 0"));
    assert!(said(|e| e.tint.a = 0.)?.contains("`tint`"));
    assert!(said(|e| e.speed = 0.)?.contains("`speed`"));
    assert!(said(|e| e.since = 500)?.contains("starts at tick 500"));
    assert!(said(|e| e.effect = "smoek".into())?.contains("did you mean `smoke`"));
    Ok(())
}

#[test]
fn nonsense_is_survived() -> Result<()> {
    let (mut stage, mut particles, mut world, entity) = setup(EVERYTHING, [0.; 3])?;
    let mut said = |world: &World, tick: u64, what: &str| -> Result<()> {
        particles.follow(world, tick);
        stage.draw(&mut particles).map_err(|fault| Fault::new(format!("{what}: {fault}")))?;
        particles.report(&stage.gpu)?;
        Ok(())
    };
    let usual = Transform::default();
    let infinite = Vec3::splat(f32::INFINITY);
    for (i, place) in [
        Transform { scale: Vec3::ZERO, ..usual },
        Transform { scale: Vec3::new(1., 0., 1.), ..usual },
        Transform { position: Vec3::splat(f32::NAN), ..usual },
        Transform { position: infinite, ..usual },
        Transform { position: Vec3::splat(1e30), ..usual },
        Transform { scale: Vec3::splat(-1e9), ..usual },
        usual,
    ]
    .into_iter()
    .enumerate()
    {
        world.insert(entity, place);
        said(&world, i as u64 * 9 + 1, &format!("{place:?}"))?;
    }
    let changes: [fn(&mut Emitter); 9] = [
        |e| e.scale = f32::NAN,
        |e| e.scale = -1.,
        |e| e.speed = f32::NAN,
        |e| e.speed = f32::INFINITY,
        |e| e.speed = 1e9,
        |e| e.speed = -1.,
        |e| e.since = u64::MAX,
        |e| (e.until, e.since) = (Some(0), 50),
        |e| (0..40).for_each(|i| e.burst(i, u32::MAX)),
    ];
    for change in changes {
        let mut emitter = Emitter::new("it", 0);
        change(&mut emitter);
        world.insert(entity, emitter.clone());
        for tick in [70, 72, 100_000] {
            said(&world, tick, &format!("{emitter:?}"))?;
        }
    }
    Ok(())
}

#[test]
fn a_spark_that_is_lifted_out_of_the_ground_is_no_ray() -> Result<()> {
    // The last one comes at the very end of a step, so what lifts it takes no time. The camera stands a little to the
    // side, or the ray would hide between two pixels.
    let (mut stage, mut particles, mut world, entity) = setup(source("sparks").expect("it is there"), [0.; 3])?;
    stage.look([0.03, 6., 6.], [0.03, 6., 0.]);
    for seed in 0..6 {
        world.insert(entity, Emitter::new("it", 0).seed(seed));
        for tick in 28..=32 {
            particles.seek(&world, tick);
            let picture = stage.draw(&mut particles)?;
            // The upper half is more than six metres above the ground, and no spark flies that high.
            let half = &picture.rgba[..picture.rgba.len() / 2];
            let lit = half.chunks_exact(4).filter(|p| **p != picture.rgba[..4]).count();
            assert_eq!(lit, 0, "tick {tick} of seed {seed}");
        }
    }
    Ok(())
}
#[test]
fn solid_things_of_the_last_picture_stop_particles() -> Result<()> {
    let text = "loop = false\n[emitters.a]\nburst = 300\nshape = { box = { size = [1, 0, 1] } }\nspeed = 0\ngravity = 9.8\n\
                lifetime = 60\nsize = 0.05\ncollide = { depth = true, bounce = 0, friction = 1 }";
    // A flat picture of the same particles, a map for example, has another zero but no depth.
    for (x, map) in [(0., false), (65536., true)] {
        let (mut stage, mut particles, world, _) = setup(text, [x, 2., 0.])?;
        stage.look([x, 3., 6.], [x, 0.5, 0.]);
        stage.block([x, 0.25, 0.], [4., 0.5, 4.], [0.5, 0.5, 0.5, 1.])?;
        for tick in 1..=120 {
            particles.follow(&world, tick);
            stage.draw(&mut particles)?;
            if map {
                flat(&mut stage, &mut particles, Vec2::ZERO, |_, _, _| Ok(()))?;
            }
        }
        let bounds = particles.report(&stage.gpu)?.remove(0).bounds.expect("they are alive");
        assert!((bounds.position.y - 0.5).abs() < 0.1, "{bounds:?} at {x}");
    }
    Ok(())
}

const FLAT: FlatTarget = FlatTarget { format: TextureFormat::Rgba8Unorm, samples: 1, depth: None };
/// What a flat game shows, and what it was told to draw. `between` can record something else before that is drawn.
fn flat(
    stage: &mut Stage,
    particles: &mut Particles,
    center: Vec2,
    between: impl FnOnce(&mut Stage, &mut Graph, &mut Particles) -> Result<()>,
) -> Result<(Image, Vec<(Entity, i32)>)> {
    let eye = FlatEye { center, height: 120., degrees: 0., size: SMALL };
    let mut graph = Graph::new(&stage.gpu, 1)?;
    let items = particles.prepare_flat(&stage.gpu, &mut graph, &eye, FLAT)?;
    between(stage, &mut graph, particles)?;
    let size = Extent3d { width: SMALL[0], height: SMALL[1], depth_or_array_layers: 1 };
    let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC;
    let picture = agentengine_gpu::texture(&stage.gpu.device, "flat", size, FLAT.format, 1, usage);
    let view = picture.create_view(&Default::default());
    {
        let mut pass = graph.render(
            "flat",
            &[Some(RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store },
            })],
            None,
        );
        (0..items.len()).for_each(|i| particles.draw_flat(&mut pass, i));
    }
    graph.submit(&stage.gpu)?;
    Ok((pixels(&stage.gpu, &picture)?, items.iter().map(|i| (i.entity, i.layer)).collect()))
}

#[test]
fn a_flat_game_draws_them_with_its_own_camera() -> Result<()> {
    let text = "[emitters.a]\nburst = 200\nspeed = 0\nlifetime = 9\nsize = 8\nalpha = 1\nshape = { sphere = { radius = 20 } }\n\
                texture = \"square\"\ncolor = \"lime\"\n[emitters.over]\nburst = 1\nspeed = 0\nlifetime = 9\nsize = 10\n\
                alpha = 1\nlayer = 1\ntexture = \"square\"\ncolor = \"red\"";
    let (mut stage, mut particles, mut world, entity) = setup(text, [0.; 3])?;
    world.remove::<Transform>(entity);
    world.insert(entity, Transform2 { position: Vec2::new(300., 100.), ..Default::default() });
    particles.for_flat(&stage.gpu, FLAT)?;
    particles.finish_loading();
    particles.follow(&world, 3);
    let center = Vec2::new(320., 100.);
    let (alone, items) = flat(&mut stage, &mut particles, center, |_, _, _| Ok(()))?;
    assert_eq!(items, [(entity, 0), (entity, 1)]);
    // One unit is one pixel. The middle of the effect is 20 to the left of the middle of the picture.
    let at = |x: usize, y: usize| [0, 1, 2].map(|c| alone.rgba[(y * SMALL[0] as usize + x) * 4 + c]);
    assert_eq!(at(60, 60), [255, 0, 0]);
    assert_eq!(at(60, 50), [0, 255, 0]);
    assert_eq!([at(60, 30), at(95, 60), at(110, 60)], [[0; 3]; 3]);
    // A scene that is recorded before the flat pass has a picture of its own.
    let (with, _) = flat(&mut stage, &mut particles, center, |stage, graph, particles| {
        stage.renderer.record_with(&stage.gpu, graph, &stage.scene, &stage.view, particles).map(|_| ())
    })?;
    assert_eq!(difference(&alone, &with), 0);
    Ok(())
}

#[test]
fn a_picture_keeps_its_moment_until_it_is_submitted() -> Result<()> {
    let text = "[emitters.a]\nburst = 1\nspeed = 3\nspread = 0\nlifetime = 9\nsize = 1\nalpha = 1\ntexture = \"square\"\n\
                color = \"red\"";
    let (mut stage, mut particles, world, _) = setup(text, [0.; 3])?;
    stage.look([0., 0., 8.], [0.; 3]);
    let targets = [(); 3].map(|()| agentengine_render::Texture::target(SMALL[0], SMALL[1]));
    let mut pictures = [vec![], vec![]];
    for (joined, made) in pictures.iter_mut().enumerate() {
        particles.clear();
        particles.read("it", "it.toml", text).expect("it is right");
        // A later tick, then other colours in the same tick.
        for (target, (tick, color)) in targets.iter().zip([(10, "red"), (60, "red"), (60, "blue")]) {
            particles.read("it", "it.toml", &text.replace("red", color)).expect("it is right");
            particles.follow(&world, tick);
            stage.view.target = Target::Texture(target.clone()?);
            stage.renderer.record_with(&stage.gpu, &mut stage.graph, &stage.scene, &stage.view, &mut particles)?;
            if joined == 0 {
                stage.graph.submit(&stage.gpu)?;
            }
        }
        if joined == 1 {
            stage.graph.submit(&stage.gpu)?;
        }
        for target in &targets {
            made.push(pixels(&stage.gpu, &stage.renderer.texture(&stage.gpu, &target.clone()?)?)?);
        }
    }
    let [apart, joined] = pictures;
    assert!(difference(&apart[0], &apart[1]) > 10000 && difference(&apart[1], &apart[2]) > 10000);
    let wrong: Vec<_> = apart.iter().zip(&joined).map(|(a, b)| difference(a, b)).collect();
    assert_eq!(wrong, [0; 3]);
    Ok(())
}

#[test]
fn a_changed_mesh_reaches_what_uses_it() -> Result<()> {
    let text = "[emitters.a]\nburst = 1\nspeed = 0\nlifetime = 9\nsize = 1\nalpha = 1\nblend = \"Solid\"\n\
                draw = { mesh = { name = \"thing\" } }";
    let (mut stage, mut particles, world, _) = setup(text, [0.; 3])?;
    stage.look([0., 0., 8.], [0.; 3]);
    particles.add_mesh("thing", &cuboid(Vec3::splat(1.))?)?;
    particles.follow(&world, 2);
    let small = stage.draw(&mut particles)?;
    particles.add_mesh("thing", &cuboid(Vec3::splat(3.))?)?;
    assert!(difference(&small, &stage.draw(&mut particles)?) > 100_000);
    Ok(())
}

#[test]
fn half_the_pixels_look_the_same() -> Result<()> {
    // Posts and a fire between columns of smoke, near and far, in a picture with an odd size.
    let picture = |samples: u32, halves: bool| -> Result<(Image, bool)> {
        let mut stage = Stage::new([641, 361], samples)?;
        stage.sun(1.);
        stage.block([0., -0.5, 0.], [40., 1., 40.], [0.3, 0.3, 0.3, 1.])?;
        for i in 0..9 {
            stage.block([i as f32 - 4., 1., 3. - i as f32], [0.08, 2.4, 0.08], [0.7, 0.6, 0.5, 1.])?;
        }
        stage.look([0., 1.6, 8.], [0., 1.4, 0.]);
        let mut particles = Particles::new(&stage.gpu, 60)?;
        particles.set_halves(halves);
        particles.for_scene(&stage.gpu, &stage.renderer, samples)?;
        let mut world = World::new();
        for (i, name) in ["smoke", "smoke", "fire", "smoke", "fire", "smoke", "smoke"].into_iter().enumerate() {
            let entity = world.spawn(name);
            world.insert(entity, Transform::at(Vec3::new((i * 3 % 7) as f32 * 0.7 - 2., 0., i as f32 - 3.5)));
            world.insert(entity, Emitter { seed: i as u32, ..Emitter::new(name, 0) });
        }
        particles.follow(&world, 300);
        stage.renderer.record_with(&stage.gpu, &mut stage.graph, &stage.scene, &stage.view, &mut particles)?;
        let passes = stage.graph.submit(&stage.gpu)?.wait(&stage.gpu)?.map_or(Vec::new(), |t| t.passes);
        let image = stage.draw(&mut particles)?;
        Ok((image, passes.iter().any(|(name, _)| *name == "half layers")))
    };
    for samples in [1, 4] {
        let ((full, none), (half, some)) = (picture(samples, false)?, picture(samples, true)?);
        assert_eq!((none, some), (false, true));
        let apart: Vec<u8> = full.rgba.iter().zip(&half.rgba).map(|(a, b)| a.abs_diff(*b)).collect();
        let mean = apart.iter().map(|d| f64::from(*d)).sum::<f64>() / apart.len() as f64;
        let seen = apart.iter().filter(|d| **d > 12).count() as f64 / apart.len() as f64;
        assert!(mean < 0.5 && seen < 0.001, "{samples} samples: {mean} on average, {seen} of all more than 12");
    }
    Ok(())
}

/// In a scene that holds light they cover and shine as they do otherwise, and strong ones are left to the curve.
#[test]
fn particles_draw_into_a_scene_of_light() -> Result<()> {
    let text = |blend: &str, color: &str| {
        format!(
            "[emitters.a]\nburst = 1\nspeed = 0\nlifetime = 9\nsize = 40\nblend = \"{blend}\"\ncolor = \"{color}\"\n\
             texture = \"square\"\nalpha = 0.6\nsoft = 0\n"
        )
    };
    let mut shown = vec![];
    for (blend, color) in [("Alpha", "#c04020"), ("Alpha", "#101014"), ("Add", "#603010")] {
        let (mut stage, mut particles, world, _) = setup(&text(blend, color), [0.; 3])?;
        stage.look([0., 0., 3.], [0.; 3]);
        stage.view.environment.background = agentengine_core::Color::rgb(0.5, 0.5, 0.5);
        particles.follow(&world, 1);
        let mut middle = |range| -> Result<[i32; 3]> {
            stage.view.environment.range = range;
            let picture = stage.draw(&mut particles)?;
            let at = (SMALL[0] * SMALL[1] / 2 + SMALL[0] / 2) as usize * 4;
            Ok([0, 1, 2].map(|i| i32::from(picture.rgba[at + i])))
        };
        shown.push((
            blend,
            color,
            middle(Range::Display)?,
            middle(Range::Scene { tone: Tone::Neutral, exposure: 0. })?,
        ));
    }
    assert!(shown.iter().all(|(_, _, a, b)| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 25)), "{shown:?}");
    Ok(())
}

/// What gets light and covers is as bright as a wall in the same light, however strong that is. So it cannot be seen
/// before one.
#[test]
fn smoke_in_strong_light_is_as_bright_as_a_wall() -> Result<()> {
    for (blend, alpha) in [("Solid", 1.), ("Alpha", 1.), ("Alpha", 0.5)] {
        let text = format!(
            "[emitters.a]\nburst = 1\nspeed = 0\nlifetime = 9\nsize = 1\nblend = \"{blend}\"\ncolor = \"white\"\n\
             texture = \"square\"\nalpha = {alpha}\nsoft = 0\nlit = true\n"
        );
        let (mut stage, mut particles, world, _) = setup(&text, [0.; 3])?;
        stage.look([0., 0., 3.], [0.; 3]);
        stage.block([0., 0., -2.], [90., 90., 1.], [1.; 4])?;
        particles.follow(&world, 1);
        for (energy, exposure) in [(1., 0.), (1.3, 0.), (4., -2.), (8., -3.)] {
            stage.view.environment.ambient = agentengine_core::Color::WHITE;
            stage.view.environment.ambient_energy = energy;
            stage.view.environment.range = Range::Scene { tone: Tone::Agx, exposure };
            let picture = stage.draw(&mut particles)?;
            let at = |x: u32| i32::from(picture.rgba[((SMALL[1] / 2 * SMALL[0] + x) * 4) as usize]);
            let (smoke, wall) = (at(SMALL[0] / 2), at(4));
            assert!((smoke - wall).abs() <= 3, "{blend} {alpha} in a light of {energy}: {smoke} before {wall}");
        }
    }
    Ok(())
}

/// Air takes their light too, up to where they are, and that of those that only add light. It gives its own light once.
#[test]
fn particles_stand_in_the_air() -> Result<()> {
    let text = |blend: &str| {
        format!(
            "[emitters.a]\nburst = 1\nspeed = 0\nlifetime = 9\nsize = 40\nblend = \"{blend}\"\ncolor = \"#a0a0a0\"\n\
             texture = \"square\"\nalpha = 0.6\nsoft = 0\n"
        )
    };
    for (blend, range) in
        ["Alpha", "Add"].into_iter().zip([Range::Display, Range::Scene { tone: Tone::Neutral, exposure: 0. }])
    {
        let (mut stage, mut particles, world, _) = setup(&text(blend), [0.; 3])?;
        stage.look([0., 0., 3.], [0.; 3]);
        stage.view.environment.range = range;
        stage.view.environment.ambient_energy = 0.;
        particles.follow(&world, 1);
        let light = !matches!(range, Range::Display);
        particles.for_air(&stage.gpu, &stage.renderer, 1, light)?;
        let mut middle = |density: Option<f32>, ambient, blows| -> Result<i32> {
            stage.view.environment.ambient_energy = ambient;
            stage.view.environment.air = density.map(|density| Air { density, height: 0., ..Air::default() });
            particles.follow(&world, if blows { 1 } else { 900 });
            let picture = stage.draw(&mut particles)?;
            Ok(i32::from(picture.rgba[(SMALL[0] * SMALL[1] / 2 + SMALL[0] / 2) as usize * 4]))
        };
        let [clear, thin, thick] = [None, Some(0.2), Some(9.)].map(|density| middle(density, 0., true));
        let [clear, thin, thick] = [clear?, thin?, thick?];
        assert!(clear > thin + 15 && thin > thick + 30 && thick <= 2, "{blend}: {clear} {thin} {thick}");
        let (with, without) = (middle(Some(9.), 1., true)?, middle(Some(9.), 1., false)?);
        assert!(with.abs_diff(without) <= 2 && without > 60, "{blend}: {with} {without}");
    }
    Ok(())
}

/// The first half of its picture is empty, a quarter only shines, and the last one covers half of what is behind it.
#[test]
fn air_shows_nothing_of_an_empty_part_of_a_flame() -> Result<()> {
    let texel = |x: u32| match x {
        0..32 => [0; 4],
        32..48 => [160, 80, 40, 0],
        _ => [128, 64, 32, 128],
    };
    let flame = Picture::new([64, 1], (0..64).flat_map(texel).collect())?;
    for (range, lit) in [Range::Display, Range::Scene { tone: Tone::Neutral, exposure: 0. }]
        .into_iter()
        .flat_map(|range| [(range, false), (range, true)])
    {
        let text = format!(
            "[emitters.a]\nburst = 1\nspeed = 0\nlifetime = 9\nsize = 4\nblend = \"Premultiplied\"\ncolor = \"white\"\n\
             texture = \"flame\"\nalpha = 1\nsoft = 0\nlit = {lit}\n"
        );
        let (mut stage, mut particles, world, _) = setup(&text, [0.; 3])?;
        particles.add_texture(&stage.gpu, "flame", &flame)?;
        stage.look([0., 0., 3.], [0.; 3]);
        (stage.view.environment.range, stage.view.environment.ambient_energy) = (range, 0.4);
        particles.for_air(&stage.gpu, &stage.renderer, 1, !matches!(range, Range::Display))?;
        particles.follow(&world, 1);
        // How much brighter each part of it makes the picture.
        let mut shown = |density| -> Result<[i32; 3]> {
            stage.view.environment.air = Some(Air { density, height: 0., ..Air::default() });
            let with = stage.draw(&mut particles)?;
            stage.renderer.draw(&stage.gpu, &mut stage.graph, &stage.scene, &stage.view)?.0.wait(&stage.gpu)?;
            let without = stage.renderer.read_back(&stage.gpu)?;
            let row = (SMALL[0] * SMALL[1] / 2) as f32;
            let at = [0.25, 0.6, 0.9].map(|part| (row + part * SMALL[0] as f32) as usize * 4);
            Ok(at.map(|at| i32::from(with.rgba[at]) - i32::from(without[at])))
        };
        let (thin, middle, thick) = (shown(0.01)?, shown(0.3)?, shown(9.)?);
        let told = format!("{range:?} {lit}: {thin:?} {middle:?} {thick:?}");
        assert!([thin, middle, thick].iter().all(|v| v[0].abs() <= 1), "{told}");
        assert!(thick.iter().all(|v| v.abs() <= 1) && thin[1] > middle[1] && middle[1] > 9, "{told}");
    }
    Ok(())
}

/// They write no depth, and still a lens knows how far away they are and not only what is behind them.
#[test]
fn a_lens_is_sharp_at_particles() -> Result<()> {
    for (blend, half) in [("Alpha", false), ("Add", false), ("Alpha", true)] {
        let text = format!(
            "[emitters.a]\nburst = 1\nspeed = 0\nlifetime = 9\nsize = 1\nblend = \"{blend}\"\ncolor = \"#d0a060\"\n\
             texture = \"square\"\nalpha = 0.9\nsoft = 0\n"
        );
        let (mut stage, mut particles, world, _) = setup(&text, [0.; 3])?;
        particles.set_halves(half);
        stage.look([0., 0., 3.], [0.; 3]);
        stage.view.environment.range = Range::Scene { tone: Tone::Neutral, exposure: 0. };
        stage.block([0., 0., -60.], [900., 900., 1.], [0.1, 0.1, 0.1, 1.])?;
        particles.follow(&world, 1);
        let plain = stage.draw(&mut particles)?;
        let mut apart = |distance| -> Result<u64> {
            stage.view.environment.focus = Some(Focus { distance, opening: 0.15, ..Focus::default() });
            Ok(difference(&stage.draw(&mut particles)?, &plain))
        };
        let [there, near, far] = [apart(3.)?, apart(0.3)?, apart(30.)?];
        assert!(there < 12_000 && near > 30_000 && far > 30_000, "{blend} {half}: {there} {near} {far}");
    }
    Ok(())
}
