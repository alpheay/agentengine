//! The shadows of particles before the sun and before lamps.
mod common;
use agentengine_core::{Basis, Result, Transform3D, Vec3};
use agentengine_particles::*;
use agentengine_render::{
    Air, Cloud, Directional, LampQuality, LampShadow, Light, Node, NodeId, Projection, Range, Shadows, Spot, Tone,
};
use agentengine_testkit::Image;
use agentengine_world::{Transform, World};
use common::{Stage, difference};

const SMALL: [u32; 2] = [160, 120];
/// A ball of smoke that stands still.
const BALL: &str = "[emitters.a]\nburst = 60\nspeed = 0\nlifetime = 100\nsize = 0.8\nalpha = 0.4\n\
                    shape = { sphere = { radius = 0.6 } }\n";

/// A floor whose top is at 0 and a camera that sees only a piece of it in the middle, without any smoke before it.
fn yard() -> Result<Stage> {
    let mut stage = Stage::new(SMALL, 1)?;
    stage.view.environment.guest_shadows = true;
    stage.view.environment.ambient_energy = 0.2;
    stage.block([0., -0.5, 0.], [40., 1., 40.], [0.6, 0.6, 0.6, 1.])?;
    stage.look([0., 1.6, 1.6], [0.; 3]);
    Ok(stage)
}
/// The sun shines along +x and down, so that the shadow of what is at (-3, 3, 0) is at 0.
fn low_sun(stage: &mut Stage) {
    let pose = Transform3D::IDENTITY.looking_at(Vec3::new(1., -1., 0.), Vec3::UP);
    stage.view.environment.sun = Some(Directional { pose: pose.into(), energy: 1., ..Default::default() });
    stage.view.environment.shadows = Some(Shadows { distance: 40., bias: 0.5, normal_bias: 6., ..Default::default() });
}
fn lamp(stage: &mut Stage, at: [f32; 3], light: Light) -> NodeId {
    let pose = Transform3D::new(Basis::IDENTITY, Vec3::from(at));
    let pose = if light.spot.is_some() { pose.looking_at(Vec3::from(at) - Vec3::UP, Vec3::BACK) } else { pose };
    stage.scene.add(Node::from(light).at(pose))
}
/// Particles with this effect as `it`, once at a place.
fn smoke(stage: &Stage, text: &str, at: [f32; 3]) -> Result<(Particles, World)> {
    let mut particles = Particles::new(&stage.gpu, 60)?;
    particles.add("it", read("test.toml", text).unwrap_or_else(|faults| panic!("{faults:#?}")));
    particles.for_scene(&stage.gpu, &stage.renderer, 1)?;
    let mut world = World::new();
    let entity = world.spawn("it");
    world.insert(entity, Transform::at(Vec3::from(at)));
    world.insert(entity, Emitter::new("it", 0));
    particles.follow(&world, 30);
    Ok((particles, world))
}
/// The picture with an effect at a place.
fn shot(stage: &mut Stage, text: &str, at: [f32; 3]) -> Result<Image> {
    let (mut particles, _) = smoke(stage, text, at)?;
    stage.draw(&mut particles)
}
/// How bright the middle of a picture is, from 0 to 255.
fn middle(image: &Image) -> f32 {
    beside(image, 0)
}
/// The same so many pixels to the right of it and below it.
fn beside(image: &Image, by: i32) -> f32 {
    let [x, y] = [image.width, image.height].map(|side| (side / 2).saturating_add_signed(by));
    let all = (y - 6..y + 6).flat_map(|y| (x - 6..x + 6).map(move |x| (y * image.width + x) as usize * 4));
    all.map(|i| f32::from(image.rgba[i])).sum::<f32>() / 144.
}
fn passes(stage: &mut Stage, particles: &mut Particles) -> Result<Vec<&'static str>> {
    stage.renderer.record_with(&stage.gpu, &mut stage.graph, &stage.scene, &stage.view, particles)?;
    let timings = stage.graph.submit(&stage.gpu)?.wait(&stage.gpu)?;
    Ok(timings.map_or(Vec::new(), |t| t.passes.into_iter().map(|p| p.0).collect()))
}

#[test]
fn smoke_darkens_only_what_is_behind_it() -> Result<()> {
    let mut stage = yard()?;
    low_sun(&mut stage);
    let at = [-3., 3., 0.];
    let (mut none, world) = smoke(&stage, BALL, at)?;
    let open = stage.draw(&mut none)?;
    let seen = passes(&mut stage, &mut none)?;
    assert!(!seen.is_empty() && seen.iter().all(|name| !name.contains("smoke")), "{seen:?}");
    // With a hot reload it gets one.
    let shaded = |part: f32| format!("{BALL}shadow = {part}");
    none.add("it", read("test.toml", &shaded(1.)).unwrap());
    none.follow(&world, 30);
    let full = stage.draw(&mut none)?;
    assert!(passes(&mut stage, &mut none)?.contains(&"smoke before the sun"));
    let half = middle(&shot(&mut stage, &shaded(0.4), at)?);
    let (bright, dark) = (middle(&open), middle(&full));
    assert!(dark < 0.6 * bright && dark + 10. < half && half + 10. < bright, "{dark}, {half} and {bright}");
    // Only the environment lets it be seen.
    stage.view.environment.guest_shadows = false;
    let [with, without] = [shaded(1.), BALL.into()].map(|text| shot(&mut stage, &text, at));
    assert_eq!(difference(&with?, &without?), 0);
    stage.view.environment.guest_shadows = true;
    // What is between the sun and the smoke, or beside it, gets all the light.
    for (at, name) in [([3., -3., 0.], "behind the floor"), ([-3., 3., 4.], "beside")] {
        let image = shot(&mut stage, &shaded(1.), at)?;
        assert!((middle(&image) - bright).abs() < 1., "{name}: {} and {bright}", middle(&image));
    }
    let hidden = middle(&shot(&mut stage, &shaded(1.).replace("alpha = 0.4", "alpha = 0.001"), at)?);
    assert!((hidden - bright).abs() < 2., "what nobody can see casts none: {hidden} and {bright}");
    Ok(())
}

#[test]
fn all_that_can_be_drawn_casts_a_shadow() -> Result<()> {
    let mut stage = yard()?;
    low_sun(&mut stage);
    let at = [-3., 3., 0.];
    let still =
        "burst = 60\nspeed = 0\nlifetime = 100\nsize = 0.6\nalpha = 0.5\nshape = { sphere = { radius = 0.5 } }\n";
    let moving = "rate = 60\nlifetime = 0.5\nspeed = 0.8\nspread = 60\nalpha = 0.6\n";
    for (name, text) in [
        ("texture", format!("[emitters.a]\n{still}texture = \"smoke\"\nblend = \"Add\"\n")),
        ("solid", format!("[emitters.a]\n{still}texture = \"leaf\"\nblend = \"Solid\"\nlit = true\n")),
        ("quad", format!("[emitters.a]\n{still}draw = {{ mesh = {{ name = \"quad\" }} }}\nangle = [0, 360]\n")),
        ("cube", format!("[emitters.a]\n{still}draw = {{ mesh = {{ name = \"cube\" }} }}\n")),
        ("stretched", format!("[emitters.a]\n{moving}size = 0.3\ndraw = {{ stretched = {{ by_speed = 0.5 }} }}\n")),
        ("ribbon", format!("[emitters.a]\n{moving}size = 0.5\ndraw = {{ ribbon = {{}} }}\n")),
        ("trail", format!("[emitters.a]\n{moving}size = 0.4\ntrail = {{ seconds = 0.4 }}\n")),
        (
            "child",
            "[emitters.b]\nburst = 40\nspeed = 0\nlifetime = 0.2\nalpha = 0.01\n[emitters.a]\nafter = { emitter = \"b\" }\nspeed = 0\nlifetime = 100\nsize = 1.2\nalpha = 0.5\nshadow = 1\n"
                .to_string(),
        ),
    ] {
        let with = if name == "child" { text.clone() } else { format!("{text}shadow = 1\n") };
        let [open, dark] = [text.replace("shadow = 1\n", ""), with].map(|text| shot(&mut stage, &text, at));
        let (open, dark) = (middle(&open?), middle(&dark?));
        assert!(dark < 0.93 * open, "{name}: {dark} and {open}");
    }
    Ok(())
}

#[test]
fn lamps_shine_through_smoke_and_keep_their_maps() -> Result<()> {
    let round = Light { energy: 3., range: 9., ..Default::default() };
    let spot = Light { spot: Some(Spot { angle: 40., shadow: true, attenuation: 1. }), ..round };
    for (name, light, casts) in
        [("a lamp", round, true), ("the only spotlight", spot, false), ("a spotlight in the atlas", spot, true)]
    {
        let mut stage = yard()?;
        // The camera looks from below the smoke.
        let own = lamp(&mut stage, [0., 5., 0.], light);
        stage.scene[own].casts = casts.then(LampShadow::default);
        let open = middle(&shot(&mut stage, BALL, [0., 3., 0.])?);
        let shaded = format!("{BALL}shadow = 1");
        let (mut particles, mut world) = smoke(&stage, &shaded, [0., 3., 0.])?;
        let dark = middle(&stage.draw(&mut particles)?);
        assert!(dark < 0.6 * open, "{name}: {dark} and {open}");
        let above = middle(&shot(&mut stage, &shaded, [0., 7., 0.])?);
        assert!((above - open).abs() < 1., "{name}, smoke above it: {above} and {open}");
        if casts {
            // The smoke moves and the map of the solid things stays.
            let entity = world.first::<Emitter>().unwrap().0;
            for tick in 31..34 {
                world.insert(entity, Transform::at(Vec3::new(0.1 * tick as f32 - 3., 3., 0.)));
                particles.follow(&world, tick);
                stage.draw(&mut particles)?;
                assert_eq!(stage.renderer.lamps()?.redrawn, 0, "{name}");
            }
        }
    }
    Ok(())
}

/// A game gives the light of its sun to `fill`, and the sun has only the shadow.
#[test]
fn lit_smoke_in_a_game_is_dark_on_its_far_side() -> Result<()> {
    let mut stage = yard()?;
    low_sun(&mut stage);
    let sun = stage.view.environment.sun.unwrap();
    stage.view.environment.sun = Some(Directional { energy: 0., ..sun });
    // The light comes from the upper left.
    stage.look([-3., 3., 4.], [-3., 3., 0.]);
    let mut sides = |fill: Directional| -> Result<[[f32; 2]; 2]> {
        stage.view.environment.fill = Some(Directional { layers: 0, ..fill });
        let mut take = |text: &str| -> Result<[f32; 2]> {
            let image = shot(&mut stage, &format!("{BALL}lit = true\n{text}"), [-3., 3., 0.])?;
            Ok([-14, 14].map(|by| beside(&image, by)))
        };
        Ok([take("")?, take("shadow = 1")?])
    };
    let [open, dark] = sides(sun)?;
    assert!(dark[0] > 0.8 * open[0] && dark[1] < 0.85 * open[1], "{dark:?} and {open:?}");
    // Light that comes from elsewhere has no shadow at all.
    let pose = Transform3D::IDENTITY.looking_at(Vec3::new(-1., -1., -1.), Vec3::UP);
    let [open, dark] = sides(Directional { pose: pose.into(), ..sun })?;
    assert_eq!(open, dark);
    Ok(())
}

#[test]
fn smoke_takes_only_what_it_needs_of_the_budget() -> Result<()> {
    let mut stage = yard()?;
    stage.look([0., 9., 14.], [0., 2., 0.]);
    stage.renderer.set_lamp_quality(LampQuality { redraws: 4, ..Default::default() });
    let light = Light {
        energy: 3.,
        range: 9.,
        spot: Some(Spot { angle: 20., shadow: true, attenuation: 1. }),
        ..Default::default()
    };
    let lamps = [-6., -2., 2., 6.].map(|x| lamp(&mut stage, [x, 5., 0.], light));
    for lamp in lamps {
        stage.scene[lamp].casts = Some(LampShadow::default());
    }
    for (at, size, left) in [([60., 3., 0.], 0.8, 4), ([-6., 3., 0.], 0.8, 3), ([0., 3., 0.], 20., 2)] {
        let text = BALL.replace("size = 0.8", &format!("size = {size}"));
        let (mut particles, _) = smoke(&stage, &format!("{text}shadow = 1"), at)?;
        stage.draw(&mut particles)?;
        lamps.iter().for_each(|lamp| stage.scene[*lamp].transform.origin.x += 0.1);
        stage.draw(&mut particles)?;
        assert_eq!(stage.renderer.lamps()?.redrawn, left, "smoke at {at:?}");
    }
    Ok(())
}

#[test]
fn the_air_behind_smoke_gets_less_light() -> Result<()> {
    let mut stage = Stage::new(SMALL, 1)?;
    low_sun(&mut stage);
    let environment = &mut stage.view.environment;
    environment.guest_shadows = true;
    // Only where the sun comes through the smoke, and nothing else is in the picture.
    let place = Transform3D::new(Basis::IDENTITY, Vec3::new(-1.4, 1.4, 0.)).into();
    let cloud = Cloud { place, size: Vec3::ONE, density: 2., ..Default::default() };
    environment.air = Some(Air { density: 0., clouds: vec![cloud], ..Default::default() });
    stage.look([-1.4, 1.4, 6.], [-1.4, 1.4, 0.]);
    let light = Range::Scene { tone: Tone::Agx, exposure: 0. };
    for range in [Range::Display, light] {
        stage.view.environment.range = range;
        let pictures = [BALL.into(), format!("{BALL}shadow = 1")].map(|text| shot(&mut stage, &text, [-3., 3., 0.]));
        let [open, dark] = pictures.map(|picture| picture.map(|picture| middle(&picture)));
        let (open, dark) = (open?, dark?);
        assert!(dark < 0.9 * open, "{range:?}: {dark} and {open}");
    }
    Ok(())
}

#[test]
fn the_shadow_belongs_to_the_tick_and_not_to_the_camera() -> Result<()> {
    let mut stage = yard()?;
    low_sun(&mut stage);
    let text = "warm_up = 2\n[emitters.a]\nrate = 30\nlifetime = [1, 2]\nspeed = [0.4, 0.8]\nspread = 40\nsize = [0.5, 1]\n\
                turbulence = { strength = 1 }\ntexture = \"smoke\"\nangle = [0, 360]\nalpha = 0.4\nshadow = 1";
    let (mut played, world) = smoke(&stage, text, [-2.5, 2.5, 0.])?;
    for tick in 31..90 {
        played.follow(&world, tick);
        played.update(&stage.gpu)?;
    }
    played.follow(&world, 90);
    let first = stage.draw(&mut played)?;
    let (mut jumped, _) = smoke(&stage, text, [-2.5, 2.5, 0.])?;
    jumped.seek(&world, 90);
    assert_eq!(difference(&first, &stage.draw(&mut jumped)?), 0);

    // A camera that moves by whole pixels sees the same floor, moved by as much. So the shadow does not crawl.
    let height = 3.;
    stage.view.projection = Projection::Orthographic { height };
    let step = height as f32 / SMALL[1] as f32;
    let mut from_above = |pixels: i32| -> Result<Image> {
        let x = pixels as f32 * step;
        let from = Transform3D::new(Basis::IDENTITY, Vec3::new(x, 1.2, 0.));
        stage.view.camera = from.looking_at(Vec3::new(x, 0., 0.), Vec3::FORWARD).into();
        stage.draw(&mut jumped)
    };
    let still = from_above(0)?;
    let most = still.rgba.chunks_exact(4).map(|p| p[0]).max().unwrap();
    let dark = still.rgba.chunks_exact(4).filter(|p| p[0] < most / 2).count();
    assert!(dark > 500, "there is a shadow, of {dark} pixels");
    for pixels in [1, 2, 3, 4, 5] {
        let moved = from_above(pixels)?;
        let mut most = 0;
        for y in 0..SMALL[1] as i32 {
            for x in 0..SMALL[0] as i32 - pixels {
                let at = |image: &Image, x: i32| image.rgba[(y * SMALL[0] as i32 + x) as usize * 4];
                most = most.max(at(&still, x + pixels).abs_diff(at(&moved, x)));
            }
        }
        assert!(most <= 1, "{pixels} pixels: {most}");
    }
    Ok(())
}

#[test]
fn a_shadow_far_from_the_origin_is_the_same() -> Result<()> {
    let mut pictures = Vec::new();
    for far in [0., 65536.] {
        let mut stage = Stage::new(SMALL, 1)?;
        stage.view.environment.guest_shadows = true;
        stage.block([far, -0.5, 0.], [40., 1., 40.], [0.6, 0.6, 0.6, 1.])?;
        stage.look([far, 1.6, 1.6], [far, 0., 0.]);
        low_sun(&mut stage);
        pictures.push(shot(&mut stage, &format!("{BALL}shadow = 1"), [far - 3., 3., 0.])?);
    }
    let [a, b] = [0, 1].map(|i| middle(&pictures[i]));
    assert!((a - b).abs() < 3., "{a} and {b}");
    Ok(())
}

#[test]
fn with_a_shadow_nothing_compiles_after_loading_either() -> Result<()> {
    let mut stage = yard()?;
    low_sun(&mut stage);
    let shaded = format!("{BALL}shadow = 1");
    let own = lamp(&mut stage, [0., 5., 0.], Light { energy: 3., range: 9., ..Default::default() });
    stage.scene[own].casts = Some(LampShadow::default());
    let (mut particles, world) = smoke(&stage, &shaded, [-3., 3., 0.])?;
    particles.set_halves(true);
    particles.for_scene(&stage.gpu, &stage.renderer, 1)?;
    particles.follow(&World::new(), 0);
    stage.draw(&mut particles)?;
    particles.finish_loading();
    stage.renderer.finish_loading();
    let made = stage.gpu.pipelines_made();
    particles.follow(&world, 1);
    stage.draw(&mut particles)?;
    assert_eq!(stage.gpu.pipelines_made(), made);
    // One that comes too late is a fault that says what to do.
    let (mut late, world) = smoke(&stage, BALL, [-3., 3., 0.])?;
    late.finish_loading();
    late.add("it", read("test.toml", &shaded).unwrap());
    late.follow(&world, 31);
    let fault = stage.draw(&mut late).expect_err("it has no pipelines");
    assert!(fault.to_string().contains("for_scene"), "{fault}");
    Ok(())
}
