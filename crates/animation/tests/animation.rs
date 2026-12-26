//! What a game sees: animators in a world, step by step.
use agentengine_animation::*;
use agentengine_assets::{Model, read_gltf};
use agentengine_core::{Quat, Vec3};
use agentengine_reflect::{Reader, find, load_with, save, state_hash, write};
use agentengine_world::{Entity, Transform, Types, World};
use serde_json::json;
use std::sync::Arc;

const STEP: f64 = 1.0 / 60.0;

fn stage(animator: Animator) -> (World, Library, Entity) {
    let mut world = World::new();
    let hero = world.spawn("hero");
    world.with(hero, Transform::default()).with(hero, animator);
    (world, Library::with_mannequin(), hero)
}

fn run(world: &mut World, library: &Library, seconds: f64) -> Vec<String> {
    let mut events = Vec::new();
    for _ in 0..(seconds / STEP).round() as usize {
        animate(world, library, STEP);
        events.extend(agentengine_animation::events(world).map(|(_, name)| name.to_owned()));
    }
    events
}

fn animator(world: &World, entity: Entity) -> &Animator {
    world.get(entity).unwrap()
}

#[track_caller]
fn near(a: Vec3, b: Vec3, limit: f64) {
    let gap = f64::from((a.x - b.x).abs().max((a.y - b.y).abs()).max((a.z - b.z).abs()));
    assert!(gap <= limit, "{a:?} is not {b:?}, but {gap} away");
}

/// Of a node, its path, the interpolation, times and values.
type Channel<'a> = (usize, &'a str, &'a str, &'a [f32], &'a [f32]);

/// Two bones.
fn rod(channels: &[Channel], name: &str) -> Model {
    let nodes = json!([{"name": "root", "children": [1]}, {"name": "tip", "translation": [0, 1, 0]}]);
    bones(&nodes, channels, name)
}

fn bones(nodes: &serde_json::Value, channels: &[Channel], name: &str) -> Model {
    let mut data: Vec<f32> = Vec::new();
    let (mut views, mut accessors, mut list, mut samplers) = (vec![], vec![], vec![], vec![]);
    let mut add = |values: &[f32], shape: &str, width: usize| {
        views.push(json!({"buffer": 0, "byteOffset": data.len() * 4, "byteLength": values.len() * 4}));
        data.extend(values);
        let view = views.len() - 1;
        accessors
            .push(json!({"bufferView": view, "componentType": 5126, "type": shape, "count": values.len() / width}));
        view
    };
    for (node, path, interpolation, times, values) in channels {
        let input = add(times, "SCALAR", 1);
        let output = if *path == "rotation" { add(values, "VEC4", 4) } else { add(values, "VEC3", 3) };
        samplers.push(json!({"input": input, "output": output, "interpolation": interpolation}));
        list.push(json!({"sampler": samplers.len() - 1, "target": {"node": node, "path": path}}));
    }
    let bytes: Vec<u8> = data.iter().flat_map(|n| n.to_le_bytes()).collect();
    let file = json!({
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
        "nodes": nodes,
        "buffers": [{"uri": "rod.bin", "byteLength": bytes.len()}],
        "bufferViews": views, "accessors": accessors,
        "animations": [{"name": name, "channels": list, "samplers": samplers}],
    });
    read_gltf("rod.gltf", file.to_string().as_bytes(), |_| Some(bytes.clone())).unwrap().model
}

#[test]
fn one_line_changes_the_clip_softly() {
    let (mut world, library, hero) = stage(Animator::playing("mannequin", "idle"));
    run(&mut world, &library, 0.5);
    play(&mut world, hero, "run", 0.2).unwrap();
    run(&mut world, &library, 0.1);
    let weights: Vec<_> = animator(&world, hero).playing.iter().map(|p| (&*p.state, p.weight)).collect();
    assert!(
        matches!(weights[..], [("idle", a), ("run", b)] if (a - 0.5).abs() < 1e-6 && (b - 0.5).abs() < 1e-6),
        "{weights:?}"
    );
    // To say it again changes nothing.
    play(&mut world, hero, "run", 0.2).unwrap();
    run(&mut world, &library, 0.15);
    let now = animator(&world, hero);
    assert_eq!((now.playing.len(), &*now.playing[0].state, &*now.problem), (1, "run", ""));

    // An agent does the same by path, and sees what is shown.
    write(&mut world, "hero/animator/state", "\"walk\"").unwrap();
    run(&mut world, &library, 0.1);
    assert_eq!(find(&world, "hero/animator/playing/1/state").unwrap()[0].1, "walk");
    assert!(find(&world, "hero/animator/playing/1/weight").unwrap()[0].1.as_f64().unwrap() > 0.4);
    let stone = world.spawn("stone");
    assert!(play(&mut world, stone, "run", 0.2).unwrap_err().to_string().contains("no animator"));
}

#[test]
fn a_wrong_name_is_told_and_harms_nobody() {
    let (mut world, library, hero) = stage(Animator::playing("mannequin", "wlak"));
    animate(&mut world, &library, STEP);
    assert_eq!(animator(&world, hero).problem, "there is no state or clip `wlak`: did you mean `walk`?");
    assert!(library.show(&world, hero).is_some());
    world.insert(hero, Animator::playing("manequin", "walk"));
    animate(&mut world, &library, STEP);
    assert!(animator(&world, hero).problem.contains("did you mean `mannequin`?"));
    world.insert(hero, Animator::with_graph("mannequin", "hero"));
    animate(&mut world, &library, STEP);
    assert!(animator(&world, hero).problem.contains("Library::add_graph"));
}

#[test]
fn keys_are_read_as_gltf_says() {
    let at = |interpolation: &str, values: &[f32], time: f32| {
        let model = rod(&[(1, "translation", interpolation, &[0.0, 1.0, 3.0], values)], "move");
        let rig = Rig::of(&model);
        let pose = rig.sample(&rig.clips[0], time);
        pose.bones[1].position.x
    };
    let plain = [0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 6.0, 0.0, 0.0];
    assert_eq!([0.5, 2.0, 9.0].map(|t| at("LINEAR", &plain, t)), [1.0, 4.0, 6.0]);
    assert_eq!([0.99, 1.0, 2.9, 3.0].map(|t| at("STEP", &plain, t)), [0.0, 2.0, 2.0, 6.0]);
    // Value and slope at each key: 0 with slope 1, 2 with slope 1, 6 with slope 0.
    let mut cubic = [0.0; 27];
    (cubic[6], cubic[12], cubic[15], cubic[21]) = (1.0, 2.0, 1.0, 6.0);
    cubic[9] = 1.0;
    assert_eq!(at("CUBICSPLINE", &cubic, 0.5), 1.0);
    assert_eq!(at("CUBICSPLINE", &cubic, 2.0), 4.0 + 0.125 * 2.0);
}

#[test]
fn poses_blend_add_and_mask() {
    let library = Library::with_mannequin();
    let rig = library.rig("mannequin").unwrap();
    let skeleton = &rig.skeleton;
    let sample = |name: &str, time| rig.sample(rig.clip(name).unwrap(), time);
    let (idle, wave) = (sample("idle", 0.0), sample("wave", 0.9));
    let hand = skeleton.find("hand.r").unwrap();
    let foot = skeleton.find("foot.r").unwrap();
    let height = |pose: &Pose, bone| pose.place(skeleton, bone).origin.y;

    let mut half = idle.clone();
    half.blend(&wave, 0.5);
    assert!(height(&half, hand) > height(&idle, hand) + 0.1 && height(&half, hand) < height(&wave, hand) - 0.1);

    let arm = skeleton.mask(["upper_arm.r", "!hand.r"]).unwrap();
    let mut masked = sample("run", 0.2);
    let before = masked.clone();
    masked.blend_masked(&wave, 1.0, &arm);
    assert_eq!(masked.bones[skeleton.find("forearm.r").unwrap()], wave.bones[skeleton.find("forearm.r").unwrap()]);
    assert_eq!((masked.bones[hand], masked.bones[foot]), (before.bones[hand], before.bones[foot]));
    assert_eq!(skeleton.mask(["tail"]).unwrap_err(), "tail");

    // What an additive layer adds to the pose from which it was made gives its own pose back.
    let mut added = idle.clone();
    added.add(&idle, &wave, 1.0, None);
    near(added.place(skeleton, hand).origin, wave.place(skeleton, hand).origin, 1e-4);
}

const HERO: &str = r#"
start = "ground"
[parameters]
speed = 0.0
grounded = true
tired = 0.0
jump = "trigger"

[states.ground]
blend = "speed"
clips = { idle = 0, walk = 1.4, run = 4 }
pace = "speed"
[states.stroll]
clip = "walk"
pace = "speed"
[states.jump]
clip = "jump"
once = true
then = "fall"
[states.fall]
clip = "fall"
[states.wave]
clip = "wave"
layer = "arm"
once = true
then = "none"
[states.breathe]
clip = "idle"
layer = "breath"

[[transitions]]
to = "jump"
when = "jump and grounded"
fade = 0.1
[[transitions]]
from = "fall"
to = "ground"
when = "grounded and time > 0.1"
[[transitions]]
from = ["ground"]
to = "fall"
when = "not grounded"

[layers.arm]
mask = ["shoulder.r"]
[layers.breath]
additive = true
weight = "tired"
start = "breathe"

[clips.walk]
events = { footstep = [0.0, 0.5], swing = 0.25 }
"#;

fn hero() -> (World, Library, Entity) {
    let (world, mut library, entity) = stage(Animator::with_graph("mannequin", "hero"));
    library.add_graph("hero", "hero.toml", HERO).unwrap();
    library.check("mannequin", "hero").unwrap();
    (world, library, entity)
}

#[test]
fn a_graph_follows_its_parameters() {
    let (mut world, library, hero) = hero();
    animate(&mut world, &library, STEP);
    assert_eq!(animator(&world, hero).state, "ground");
    assert_eq!(animator(&world, hero).parameters["grounded"], Parameter::Switch(true));

    world.get_mut::<Animator>(hero).unwrap().set("speed", 1.4).trigger("jump");
    animate(&mut world, &library, STEP);
    let now = animator(&world, hero);
    assert_eq!((&*now.state, now.parameters["jump"]), ("jump", Parameter::Switch(false)), "a trigger is off again");
    world.get_mut::<Animator>(hero).unwrap().set("grounded", false);
    let events = run(&mut world, &library, 1.0);
    assert_eq!(events, ["takeoff", "land"]);
    assert_eq!(animator(&world, hero).state, "fall", "a jump ends in a fall");
    world.get_mut::<Animator>(hero).unwrap().set("grounded", true);
    run(&mut world, &library, 0.5);
    assert_eq!(animator(&world, hero).state, "ground");

    // A name that the graph does not have.
    world.get_mut::<Animator>(hero).unwrap().set("sped", 1.0);
    animate(&mut world, &library, STEP);
    assert_eq!(animator(&world, hero).problem, "the graph has no parameter `sped`: did you mean `speed`?");
}

#[test]
fn layers_move_a_part_of_the_body() {
    let (mut world, library, hero) = hero();
    run(&mut world, &library, 0.5);
    let place = |world: &World, bone: &str| library.bone(world, hero, bone).unwrap().origin;
    let foot = place(&world, "foot.l");
    let hand = place(&world, "hand.r");
    world.get_mut::<Animator>(hero).unwrap().play_on("arm", "wave", 0.2);
    run(&mut world, &library, 0.8);
    assert!(place(&world, "hand.r").y > hand.y + 0.6, "the arm is up");
    assert!((place(&world, "foot.l") - foot).length() < 0.02, "and the feet stand");
    run(&mut world, &library, 1.5);
    assert_eq!(animator(&world, hero).layers["arm"].state, "", "`then = none` ends the layer");
    assert!((place(&world, "hand.r") - hand).length() < 0.05);

    // Without a graph a bone is the name of the layer.
    let (mut world, library, hero) = stage(Animator::playing("mannequin", "walk"));
    world.get_mut::<Animator>(hero).unwrap().play_once_on("shoulder.r", "wave", 0.2);
    run(&mut world, &library, 0.9);
    assert!(library.bone(&world, hero, "hand.r").unwrap().origin.y > 1.4);
    run(&mut world, &library, 1.5);
    assert!(animator(&world, hero).layers.is_empty());
}

#[test]
fn once_goes_back_to_what_was_before() {
    let (mut world, library, hero) = stage(Animator::playing("mannequin", "walk"));
    run(&mut world, &library, 0.3);
    world.get_mut::<Animator>(hero).unwrap().play_once("jump", 0.1);
    run(&mut world, &library, 0.5);
    // A second one before the end of the first still leads back to walking.
    world.get_mut::<Animator>(hero).unwrap().play_once("wave", 0.1);
    run(&mut world, &library, 2.0);
    assert_eq!((&*animator(&world, hero).state, animator(&world, hero).playing.len()), ("walk", 1));
}

/// Somebody who rises out of the ground in the tick in which they come.
#[test]
fn once_before_anything_else_leads_to_the_start_of_the_graph() {
    let (mut world, library, hero) = hero();
    world.get_mut::<Animator>(hero).unwrap().play_once("jump", 0.1);
    run(&mut world, &library, 2.5);
    let now = animator(&world, hero);
    assert_eq!((&*now.state, &*now.problem), ("ground", ""));
}

#[test]
fn steps_keep_their_order_from_walk_to_run() {
    let (mut world, library, hero) = stage(Animator::playing("mannequin", "walk"));
    run(&mut world, &library, 0.35);
    let phase = animator(&world, hero).playing[0].phase;
    play(&mut world, hero, "run", 0.3).unwrap();
    animate(&mut world, &library, STEP);
    let playing = &animator(&world, hero).playing;
    assert!((playing[1].phase - phase).abs() < 0.03, "the run begins with the foot of the walk");

    // In a blend space both have one phase, and the pace of the steps follows the speed.
    let (mut world, library, hero) = self::hero();
    // Between standing and walking the steps are half as long, a walk alone gets slower.
    for (state, speed, steps) in [("ground", 1.4, 20), ("ground", 0.7, 20), ("stroll", 0.7, 10)] {
        world.get_mut::<Animator>(hero).unwrap().play(state, 0.2).set("speed", speed);
        run(&mut world, &library, 1.0);
        let steps_now = run(&mut world, &library, 10.0).iter().filter(|event| *event == "footstep").count();
        assert!(steps_now.abs_diff(steps) <= 1, "{steps_now} steps in {state} at {speed} m/s");
    }
}

#[test]
fn events_happen_exactly_once() {
    let (mut world, library, _) = stage(Animator::playing("mannequin", "walk"));
    // Longer steps than the time between two events, and shorter ones.
    let count = |world: &mut World, step: f64, steps: usize| {
        let mut count = 0;
        for _ in 0..steps {
            animate(world, &library, step);
            count += events(world).count();
        }
        count
    };
    assert_eq!(count(&mut world, 0.35, 20), 14);
    assert_eq!(count(&mut world, 0.01, 700), 14);

    let (mut world, library, hero) = hero();
    world.insert(hero, Animator { graph: "hero".into(), ..Animator::playing("mannequin", "walk") });
    let events = run(&mut world, &library, 0.9);
    assert_eq!(events, ["footstep", "swing", "footstep"], "one at 0 counts at the start");
    assert!(!animator(&world, hero).has_fired("footstep"));
}

#[test]
fn a_way_along_the_ground_can_move_the_entity() {
    // Two metres forward and a quarter to the left in one second.
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let model = rod(
        &[
            (0, "translation", "LINEAR", &[0.0, 1.0], &[0.0, 0.0, 0.0, 0.0, 0.0, -2.0]),
            (0, "rotation", "LINEAR", &[0.0, 1.0], &[0.0, 0.0, 0.0, 1.0, 0.0, half, 0.0, half]),
        ],
        "step",
    );
    for (root, moves, shows) in [("move", true, false), ("lock", false, false), ("keep", false, true)] {
        let (mut world, mut library, hero) = stage(Animator { graph: "g".into(), ..Animator::playing("rod", "step") });
        library.add("rod", &model);
        let text = format!("[clips.step]\nroot = \"{root}\"");
        library.add_graph("g", "g.toml", &text).unwrap();
        run(&mut world, &library, 0.5);
        let place = world.get::<Transform>(hero).unwrap();
        let bone = library.pose(&world, hero).unwrap().bones[0].position;
        assert_eq!(place.position.length() > 0.5, moves, "{root}: {:?}", place.position);
        assert_eq!(bone.length() > 0.5, shows, "{root}: {bone:?}");
        if moves {
            run(&mut world, &library, 3.5);
            // Four quarters lead around a square and back.
            let place = world.get::<Transform>(hero).unwrap();
            near(place.position, Vec3::ZERO, 1e-3);
            assert!(place.rotation.w.abs() > 0.999, "{:?}", place.rotation);
            assert_ne!(animator(&world, hero).moved, Vec3::ZERO);
        }
    }
}

#[test]
fn hands_reach_and_heads_look() {
    let (mut world, library, hero) = stage(Animator::playing("mannequin", "idle"));
    let place = Transform {
        position: Vec3::new(3.0, 0.0, 2.0),
        rotation: Quat::from_axis_angle(Vec3::UP, 1.0),
        ..Transform::default()
    };
    world.insert(hero, place);
    let inside = |point: Vec3| place.position + place.rotation * point;
    let (cup, bird) = (inside(Vec3::new(0.3, 1.3, -0.35)), inside(Vec3::new(3.0, 3.0, -4.0)));
    let animator = world.get_mut::<Animator>(hero).unwrap();
    animator.reach("hand.r", cup).bend = Some(Vec3::DOWN);
    animator.look_at("head", bird);
    animate(&mut world, &library, STEP);
    assert!((library.bone(&world, hero, "hand.r").unwrap().origin - cup).length() > 0.1, "it takes a moment");
    run(&mut world, &library, 0.5);
    near(library.bone(&world, hero, "hand.r").unwrap().origin, cup, 1e-3);
    let head = library.bone(&world, hero, "head").unwrap();
    let eyes = (head.basis * Vec3::FORWARD).normalized();
    assert!(eyes.dot((bird - head.origin).normalized()) > 0.995, "{eyes:?}");

    // Too far away: the arm points there and stays in one piece.
    let far = inside(Vec3::new(5.0, 1.0, 0.0));
    world.get_mut::<Animator>(hero).unwrap().reach("hand.r", far);
    run(&mut world, &library, 0.5);
    let [shoulder, hand] = ["upper_arm.r", "hand.r"].map(|bone| library.bone(&world, hero, bone).unwrap().origin);
    assert!((hand - shoulder).normalized().dot((far - shoulder).normalized()) > 0.99);

    world.get_mut::<Animator>(hero).unwrap().release("hand.r").release("head");
    run(&mut world, &library, 0.5);
    assert!(self::animator(&world, hero).goals.is_empty());
}

#[test]
fn a_chain_of_many_bones_reaches_too() {
    let (mut world, library, hero) = stage(Animator::playing("mannequin", "idle"));
    let target = Vec3::new(-0.5, 0.9, -0.55);
    // The whole way from the hips.
    world.get_mut::<Animator>(hero).unwrap().reach("hand.l", target).bones = 6;
    run(&mut world, &library, 0.5);
    let pose = library.pose(&world, hero).unwrap();
    near(library.bone(&world, hero, "hand.l").unwrap().origin, target, 3e-3);
    let skeleton = &library.rig("mannequin").unwrap().skeleton;
    for (bone, own) in pose.bones.iter().enumerate().skip(2) {
        assert_eq!(own.position, skeleton.rest.bones[bone].position, "bones keep their length");
    }
}

#[test]
fn feet_stand_on_a_slope() {
    // 20 degrees up to the right, down ahead and up ahead.
    for (x, z) in [(0.364f32, 0.0f32), (0.0, 0.364), (0.0, -0.364)] {
        let (mut world, library, hero) = stage(Animator::playing("mannequin", "idle"));
        world.insert(hero, Feet::default());
        let normal = Vec3::new(-x, 1.0, -z).normalized();
        for _ in 0..90 {
            animate(&mut world, &library, STEP);
            plant_feet(&mut world, &library, STEP, |_, from, _| {
                Some((Vec3::new(from.x, from.x * x + from.z * z, from.z), normal))
            });
        }
        let skeleton = &library.rig("mannequin").unwrap().skeleton;
        let rest = |bone: &str| skeleton.rest.place(skeleton, skeleton.find(bone).unwrap()).origin.y;
        for bone in ["toe.l", "toe.r", "foot.l", "foot.r"] {
            let place = library.bone(&world, hero, bone).unwrap();
            let above = place.origin.dot(normal) - f64::from(rest(bone));
            assert!(above.abs() < 0.015, "{bone} is {above} m too high on the slope {x} {z}");
            let up = (place.basis * Vec3::UP).normalized();
            assert!(up.dot(normal) > 0.98, "the sole of {bone} lies on the slope: {up:?}");
        }
        // Nobody stretches the legs in the air.
        for _ in 0..90 {
            plant_feet(&mut world, &library, STEP, |_, _, _| None);
        }
        assert!(world.get::<Feet>(hero).unwrap().hips.abs() < 1e-3);
    }
}

/// The bones of an animal on four legs, 0.8 metres long, as `(name, above, place)`.
const ANIMAL: [(&str, usize, [f64; 3]); 17] = [
    ("hips", 0, [0.0, 0.6, 0.0]),
    ("thigh.l", 0, [-0.1, 0.0, 0.4]),
    ("shin.l", 1, [0.0, -0.3, -0.05]),
    ("foot.l", 2, [0.0, -0.25, 0.05]),
    ("toe.l", 3, [0.0, -0.05, -0.05]),
    ("thigh.r", 0, [0.1, 0.0, 0.4]),
    ("shin.r", 5, [0.0, -0.3, -0.05]),
    ("foot.r", 6, [0.0, -0.25, 0.05]),
    ("toe.r", 7, [0.0, -0.05, -0.05]),
    ("arm.l", 0, [-0.1, 0.0, -0.4]),
    ("forearm.l", 9, [0.0, -0.3, 0.05]),
    ("forefoot.l", 10, [0.0, -0.25, -0.05]),
    ("foretoe.l", 11, [0.0, -0.05, -0.05]),
    ("arm.r", 0, [0.1, 0.0, -0.4]),
    ("forearm.r", 13, [0.0, -0.3, 0.05]),
    ("forefoot.r", 14, [0.0, -0.25, -0.05]),
    ("foretoe.r", 15, [0.0, -0.05, -0.05]),
];

#[test]
fn an_animal_stands_on_a_slope_with_all_four_feet() {
    let node = |(i, (name, _, place)): (usize, &(&str, usize, [f64; 3]))| {
        let below: Vec<usize> = (1..ANIMAL.len()).filter(|k| ANIMAL[*k].1 == i).collect();
        let mut node = json!({"name": name, "translation": place});
        if !below.is_empty() {
            node["children"] = json!(below);
        }
        node
    };
    let nodes: Vec<_> = ANIMAL.iter().enumerate().map(node).collect();
    let still: Channel = (0, "translation", "LINEAR", &[0.0, 1.0], &[0.0, 0.6, 0.0, 0.0, 0.6, 0.0]);
    let model = bones(&json!(nodes), &[still], "idle");
    // Up ahead, down ahead, to the side, and up a step of 0.2 metres.
    let slope = |x: f32, z: f32| move |at: Vec3| at.x * x + at.z * z;
    let grounds: [(&dyn Fn(Vec3) -> f32, f64); 4] = [
        (&slope(0.0, -0.4), 0.38),
        (&slope(0.0, 0.4), -0.38),
        (&slope(0.3, 0.0), 0.0),
        (&|at| if at.z < 0.0 { 0.2 } else { 0.0 }, 0.245),
    ];
    for (height, pitch) in grounds {
        let (mut world, mut library, hero) = stage(Animator::playing("animal", "idle"));
        library.add("animal", &model);
        world.insert(hero, Feet::default());
        for _ in 0..90 {
            animate(&mut world, &library, STEP);
            plant_feet(&mut world, &library, STEP, |_, from, _| {
                Some((Vec3::new(from.x, height(from), from.z), Vec3::UP))
            });
        }
        for bone in ["toe.l", "toe.r", "foretoe.l", "foretoe.r"] {
            let at = library.bone(&world, hero, bone).unwrap().origin;
            assert!((at.y - height(at)).abs() < 0.01, "{bone} is {} m above the ground", at.y - height(at));
        }
        let feet = world.get::<Feet>(hero).unwrap();
        assert!((feet.pitch - pitch).abs() < 0.02, "{} instead of {pitch}", feet.pitch);
        let ahead = library.bone(&world, hero, "hips").unwrap().basis * Vec3::FORWARD;
        assert!((f64::from(ahead.y) - feet.pitch.sin()).abs() < 1e-3, "{ahead:?}");
    }
}

#[test]
fn a_sword_stays_in_the_hand() {
    let (mut world, library, hero) = stage(Animator::playing("mannequin", "run"));
    let sword = world.spawn("sword");
    attach_to_bone(&mut world, sword, hero, "RightHand").unwrap_or_else(|fault| panic!("{fault}"));
    world.get_mut::<Attached>(sword).unwrap().bone = "hand.r".into();
    world.get_mut::<Transform>(hero).unwrap().position = Vec3::new(5.0, 0.0, 0.0);
    for _ in 0..20 {
        animate(&mut world, &library, STEP);
        near(world.global(sword).origin, library.bone(&world, hero, "hand.r").unwrap().origin, 1e-4);
    }
    let stone = world.spawn("stone");
    assert!(attach_to_bone(&mut world, sword, stone, "hand.r").is_err());
}

#[test]
fn what_was_made_for_another_figure_fits() {
    // The mannequin has no slots in its hands, and a smaller head than those who usually wear this helmet.
    let (mut world, library, hero) = stage(Animator::new("mannequin"));
    let [axe, shield, helmet] = ["handslot.r", "handslot.l", "head"].map(|bone| {
        let thing = world.spawn(bone);
        attach_to_bone(&mut world, thing, hero, bone).unwrap();
        thing
    });
    world.get_mut::<Attached>(helmet).unwrap().fits = 0.84;
    animate(&mut world, &library, STEP);
    for (thing, hand) in [(axe, "hand.r"), (shield, "hand.l")] {
        let (place, hand) = (world.global(thing), library.bone(&world, hero, hand).unwrap().origin);
        assert!((place.origin - hand).length() < 0.12 && place.origin.y < hand.y, "{place:?} {hand:?}");
        near(place.basis * Vec3::UP, Vec3::FORWARD, 0.06);
        assert!(f64::from((place.basis * Vec3::RIGHT).x) > 0.6);
    }
    let (place, head) = (world.global(helmet), library.bone(&world, hero, "head").unwrap().origin);
    near(place.origin, head, 1e-4);
    near(place.basis * Vec3::BACK, Vec3::FORWARD * (0.22 / 0.84), 0.01);
    // The other hand takes hold too.
    world.get_mut::<Attached>(axe).unwrap().second = "handslot.l".into();
    animate(&mut world, &library, STEP);
    let grip = &world.get::<Animator>(hero).unwrap().grips["hand.l"];
    assert!(grip.on == "hand.r" && grip.at != Vec3::ZERO, "{grip:?}");
    let skeleton = &library.rig("mannequin").unwrap().skeleton;
    let hangs = |bone: &str| Attached { bone: bone.into(), ..Attached::default() }.hangs_on(skeleton);
    assert!(hangs("handslot.r") && !hangs("handslot.x"));
}

#[test]
fn a_string_goes_from_the_bow_to_the_hand_while_it_is_drawn() {
    let (mut world, library, hero) = stage(Animator::playing("mannequin", "idle"));
    world.get_mut::<Transform>(hero).unwrap().position = Vec3::new(5.0, 0.0, 0.0);
    let bow = world.spawn("bow");
    attach_to_bone(&mut world, bow, hero, "hand.l").unwrap_or_else(|fault| panic!("{fault}"));
    let string = world.spawn("string");
    world.attach(string, Some(bow)).unwrap();
    let (tip, rest) = (Vec3::new(0.0, 0.8, 0.0), Vec3::new(0.0, 0.0, 0.1));
    let during = Names(vec!["run".into()]);
    let spans = Spans { bone: "hand.r".into(), to: tip, rest: Some(rest), during, stretches: true, ..Spans::default() };
    world.insert(string, spans);
    for state in ["idle", "run"] {
        world.get_mut::<Animator>(hero).unwrap().play(state, 0.0);
        for _ in 0..20 {
            animate(&mut world, &library, STEP);
            let (bow, own) = (world.global(bow), world.global(string));
            let from = if state == "run" { library.bone(&world, hero, "hand.r").unwrap().origin } else { bow * rest };
            near(own.origin, from, 1e-4);
            near(own * Vec3::FORWARD, bow * tip, 1e-4);
        }
    }
}

#[test]
fn a_save_gives_the_same_future() {
    let types = || {
        let mut types = Types::new();
        types.add::<Transform>();
        agentengine_animation::types(&mut types);
        types
    };
    let (_, library, _) = hero();
    let mut world = World::with_types(types());
    for i in 0..5 {
        let hero = world.spawn("hero");
        world.with(hero, Transform::default()).with(hero, Animator::with_graph("mannequin", "hero"));
        world.with(hero, Feet::default());
        let animator = world.get_mut::<Animator>(hero).unwrap();
        animator.set("speed", 0.9 * f64::from(i)).look_at("head", Vec3::new(1.0, 2.0, -3.0));
    }
    let go = |world: &mut World, steps: usize| {
        for i in 0..steps {
            if i % 25 == 3 {
                world.each::<&mut Animator>(|_, animator| {
                    animator.trigger("jump");
                });
            }
            animate(world, &library, STEP);
            plant_feet(world, &library, STEP, |_, from, _| Some((Vec3::new(from.x, 0.1, from.z), Vec3::UP)));
        }
    };
    go(&mut world, 40);
    let mut again: World = load_with(&save(&world), Reader::tolerant().give(Arc::new(types()))).unwrap().0;
    assert_eq!(state_hash(&world), state_hash(&again));
    go(&mut world, 60);
    go(&mut again, 60);
    assert_eq!(state_hash(&world), state_hash(&again));
    let shown = |world: &World| world.entities().map(|entity| library.show(world, entity)).collect::<Vec<_>>();
    assert_eq!(shown(&world), shown(&again));
}

#[test]
fn a_clip_fits_a_body_from_another_tool() {
    // The same person as other tools export it: in centimetres, facing +Z, with other names and bones that lie
    // along their limbs.
    let source = mannequin();
    let mut other = source.clone();
    let names = [
        ("hips", "mixamorig:Hips"),
        ("spine", "mixamorig:Spine"),
        ("chest", "mixamorig:Spine1"),
        ("neck", "mixamorig:Neck"),
        ("head", "mixamorig:Head"),
        ("head_top", "mixamorig:HeadTop_End"),
        ("shoulder", "Shoulder"),
        ("upper_arm", "Arm"),
        ("forearm", "ForeArm"),
        ("hand", "Hand"),
        ("thigh", "UpLeg"),
        ("shin", "Leg"),
        ("foot", "Foot"),
        ("toe", "ToeBase"),
    ];
    let turn = Quat::from_axis_angle(Vec3::UP, std::f64::consts::PI);
    let roll = Quat::from_axis_angle(Vec3::new(0.6, 0.0, 0.8), 1.1);
    let mut before = vec![Quat::IDENTITY; other.nodes.len()];
    for i in 0..other.nodes.len() {
        let node = &mut other.nodes[i];
        let (part, side) = node.name.split_once('.').unwrap_or((&node.name, ""));
        let name = names.iter().find(|(own, _)| *own == part).map_or(part, |(_, name)| name);
        let side = match side {
            "l" => "mixamorig:Left",
            "r" => "mixamorig:Right",
            _ => "",
        };
        node.name = format!("{side}{name}");
        let above = node.parent.map_or(turn.inverse(), |parent| before[parent as usize]);
        before[i] = if node.parent.is_some() { roll } else { Quat::IDENTITY };
        node.transform.origin = above.inverse() * (node.transform.origin * 100.0);
        node.transform.basis = (above.inverse() * before[i]).into();
    }
    other.animations.clear();

    let mut library = Library::with_mannequin();
    library.add("other", &other);
    let new = library.add_clips("other", "moves.glb", source).unwrap();
    assert_eq!(new, ["idle", "walk", "run", "jump", "fall", "wave"]);
    let (ours, theirs) = (library.rig("mannequin").unwrap(), library.rig("other").unwrap());
    for clip in ["walk", "wave"] {
        for time in [0.0, 0.3, 0.8] {
            let a = ours.sample(ours.clip(clip).unwrap(), time);
            let b = theirs.sample(theirs.clip(clip).unwrap(), time);
            for (bone, name) in [("foot.l", "LeftFoot"), ("hand.r", "RightHand"), ("head", "Head")] {
                let a = a.place(&ours.skeleton, ours.skeleton.find(bone).unwrap()).origin;
                let b = b.place(&theirs.skeleton, theirs.skeleton.find(name).unwrap()).origin;
                near(b, turn * a * 100.0, 1.0);
            }
        }
    }
    let text = describe(&other);
    assert!(text.contains("faces: +Z") && text.contains("turn = 180") && text.contains("scale = 0.01"), "{text}");
    // Nothing in common.
    library.add("rod", &rod(&[], "none"));
    let fault = library.add_clips("rod", "moves.glb", source).unwrap_err().to_string();
    assert!(fault.starts_with("moves.glb") && fault.contains("same names"), "{fault}");
}

#[test]
fn a_graph_tells_all_its_problems_with_lines() {
    let text = "[parameters]\nspeed = 0.0\n[states.go]\nclip = 'walk'\npace = 'sped'\nthen = 'stop'\n\
                [[transitions]]\nto = 'og'\nwhen = 'speed >'\n[layers.arm]\nmask = 'hand.r'\nstart = 'go'\n";
    let faults = Graph::parse("a.toml", text).unwrap_err();
    let lines: Vec<String> = faults.iter().map(ToString::to_string).collect();
    for expected in [
        "a.toml:5: there is no parameter `sped` (fix: did you mean `speed`?)",
        "a.toml:6: there is no state `stop`",
        "a.toml:8: there is no state `og` (fix: did you mean `go`?)",
        "a.toml:9: this condition cannot be read: it ends too early",
        "a.toml:12: the state `go` belongs to the whole body",
    ] {
        assert!(lines.iter().any(|line| line.starts_with(expected)), "{expected}\n{}", lines.join("\n"));
    }
    let mut library = Library::with_mannequin();
    library.add_graph("a", "a.toml", "[states.go]\nclip = 'wlak'\n[layers.arm]\nmask = ['hnad.r']\n").unwrap();
    let faults = library.check("mannequin", "a").unwrap_err();
    assert_eq!(faults[0].to_string(), "a.toml:2: the model has no clip `wlak` (fix: did you mean `walk`?)");
    assert!(
        faults[1].to_string().starts_with("a.toml:4: the model has no bone `hnad.r` (fix: did you mean `hand.r`?"),
        "{}",
        faults[1]
    );
}

#[test]
fn pictures_between_two_steps() {
    let (mut world, library, hero) = stage(Animator::playing("mannequin", "run"));
    let mut poses = Poses::new();
    animate(&mut world, &library, 0.1);
    poses.update(&world, &library);
    let first = library.show(&world, hero).unwrap();
    animate(&mut world, &library, 0.1);
    poses.update(&world, &library);
    let second = library.show(&world, hero).unwrap();
    let hand = |shown: &Shown| shown.matrices[9].origin;
    near(hand(&poses.figure(hero, 0.0).unwrap()), hand(&first), 1e-5);
    near(hand(&poses.figure(hero, 1.0).unwrap()), hand(&second), 1e-5);
    near(hand(&poses.figure(hero, 0.5).unwrap()), (hand(&first) + hand(&second)) * 0.5, 0.05);
    assert_eq!(poses.figures(0.5), [(hero, poses.figure(hero, 0.5).unwrap())]);
    world.despawn(hero);
    poses.update(&world, &library);
    assert!(poses.figure(hero, 0.5).is_none());
}

#[test]
fn an_overlay_shows_bones_names_and_goals() {
    let (mut world, library, hero) = stage(Animator::playing("mannequin", "idle"));
    world.get_mut::<Animator>(hero).unwrap().reach("hand.r", Vec3::new(0.0, 1.0, -1.0));
    animate(&mut world, &library, STEP);
    let shown = overlay(&world, &library, hero, true).unwrap();
    let bones = library.rig("mannequin").unwrap().skeleton.len();
    assert!(shown.lines.len() > 18 && shown.labels.len() == bones + 1);
    assert!(shown.lines.iter().any(|(_, to, _)| *to == Vec3::new(0.0, 1.0, -1.0)));
    assert_eq!(shown.labels.last().unwrap().1, "idle 100%");
}

/// In many games the rules run before the movement, so they read what the last step has left.
#[test]
fn a_rule_sees_the_last_step_also_after_a_load() {
    let (mut world, library, hero) = hero();
    world.get_mut::<Animator>(hero).unwrap().set("speed", 3.0);
    for _ in 0..90 {
        animate(&mut world, &library, STEP);
        let types = Types::new().add::<Animator>().add::<Transform>().clone();
        let again: World = load_with(&save(&world), Reader::tolerant().give(Arc::new(types))).unwrap().0;
        assert_eq!(animator(&world, hero), animator(&again, hero));
    }
}

/// The mannequin without clips, and with one more node in front that moves all numbers.
fn body(change: impl Fn(&str, &mut agentengine_core::Transform3D)) -> Model {
    let mut body = mannequin().clone();
    body.animations.clear();
    let extra = agentengine_assets::Node { name: "extra".into(), parent: None, mesh: None, ..body.nodes[0].clone() };
    body.nodes.insert(0, extra);
    for node in &mut body.nodes[1..] {
        node.parent = node.parent.map(|parent| parent + 1);
        change(&node.name, &mut node.transform);
    }
    for skin in &mut body.skins {
        skin.joints.iter_mut().chain(&mut skin.nodes).for_each(|node| *node += 1);
    }
    body
}

#[test]
fn all_figures_share_the_clips_of_a_file() {
    let mut library = Library::new();
    library.share_clips("moves.glb", mannequin()).add_graph("all", "all.toml", "clips_from = 'moves.glb'").unwrap();
    library.add("mannequin", mannequin());
    let alone = library.clip_memory();
    let play = |library: &Library, model: &str| {
        let mut world = World::new();
        let hero = world.spawn("hero");
        world
            .with(hero, Transform::default())
            .with(hero, Animator { graph: "all".into(), ..Animator::playing(model, "walk") });
        animate(&mut world, library, 0.3);
        assert_eq!(animator(&world, hero).problem, "");
        ["hips", "foot.l", "hand.r", "head"].map(|bone| library.bone(&world, hero, bone).unwrap().origin)
    };
    let own = play(&library, "mannequin");
    // The same bones, bones of other lengths, and bones that rest in other directions.
    library.add("twin", &body(|_, _| {}));
    assert_eq!(play(&library, "twin"), own);
    library.add("large", &body(|_, place| place.origin *= 1.25));
    library.add("small", &body(|_, place| place.origin *= 0.8));
    for (model, size) in [("large", 1.25), ("small", 0.8)] {
        assert!(library.check(model, "all").is_ok());
        play(&library, model).iter().zip(own).for_each(|(at, own)| near(*at, own * size, 2e-3));
    }
    assert_eq!(library.clip_memory(), alone, "one copy for all");
    let bent = |name: &str, place: &mut agentengine_core::Transform3D| {
        if name.starts_with("upper_arm") {
            place.basis = Quat::from_axis_angle(Vec3::BACK, if name.ends_with('l') { 0.6 } else { -0.6 }).into();
        }
    };
    library.add("bent", &body(bent)).add("bent too", &body(bent));
    near(play(&library, "bent")[1], own[1], 2e-3);
    let once = library.clip_memory();
    play(&library, "bent too");
    assert!(once > alone && library.clip_memory() == once, "what was made again is shared too");
}

#[test]
fn clips_that_do_not_fit_are_told() {
    let mut library = Library::with_mannequin();
    library.share_clips("moves.glb", mannequin());
    library.add("robot", &body(|_, _| {})).add("rod", &rod(&[], "none"));
    let mut robot = body(|_, _| {});
    robot.nodes.iter_mut().filter(|node| node.name.starts_with("shin")).for_each(|node| node.name.insert(0, 'x'));
    library.add("robot", &robot);
    let told = |library: &mut Library, model: &str, file: &str| {
        library
            .add_graph("g", "g.toml", &format!("start = 'walk'\nclips_from = ['{file}']\n[states.walk]\nclip = 'walk'"))
            .unwrap();
        library.check(model, "g").unwrap_err()[0].to_string()
    };
    assert_eq!(
        told(&mut library, "mannequin", "move.glb"),
        "g.toml:2: there are no clips of a file `move.glb` (fix: did you mean `moves.glb`?)"
    );
    let fault = told(&mut library, "robot", "moves.glb");
    assert!(
        fault.contains("moves `shin.l`, `shin.r`, and `robot` has no bone for that (fix: did you mean `xshin.l`?"),
        "{fault}"
    );
    let fault = told(&mut library, "rod", "moves.glb");
    assert!(fault.starts_with("g.toml:2: `moves.glb` moves `hips`, `head`") && fault.contains("and 6 more"), "{fault}");
}

/// How far feet slide that carry a figure, in metres, and how far it went. `velocity` is to the right and to the front,
/// and `turn` to the left in degrees per second.
fn slide(world: &mut World, library: &Library, seconds: f64, velocity: [f64; 2], turn: f64) -> (f64, f64) {
    let hero = world.find("hero").unwrap();
    let toes = |world: &World| ["toe.l", "toe.r"].map(|toe| library.bone(world, hero, toe).unwrap().origin);
    let (mut slid, mut before) = (0.0, toes(world));
    let steps = (seconds / STEP).round();
    for _ in 0..steps as usize {
        let place = world.get_mut::<Transform>(hero).unwrap();
        place.rotation = Quat::from_axis_angle(Vec3::UP, (turn * STEP).to_radians()) * place.rotation;
        place.position += place.rotation * Vec3::new(velocity[0] as f32, 0.0, -velocity[1] as f32) * STEP;
        let animator = world.get_mut::<Animator>(hero).unwrap();
        animator.set("side", velocity[0]).set("ahead", velocity[1]);
        animate(world, library, STEP);
        plant_feet(world, library, STEP, |_, from, _| Some((Vec3::new(from.x, 0.0, from.z), Vec3::UP)));
        let now = toes(world);
        for (a, b) in before.iter().zip(&now) {
            slid += if b.y < 0.035 { (b.x - a.x).hypot(b.z - a.z).into() } else { 0.0 };
        }
        before = now;
    }
    (slid, steps * STEP * velocity[0].hypot(velocity[1]))
}

const AROUND: &str = r#"
[parameters]
side = "told"
ahead = "told"
[states.go]
blend = "side"
blend_y = "ahead"
clips = { idle = [0, 0], walk = [0, 0.8], run = [0, 2.3] }
pace = ["side", "ahead"]
"#;

#[test]
fn feet_go_where_the_figure_goes() {
    let mut library = Library::with_mannequin();
    library.add_graph("around", "around.toml", AROUND).unwrap();
    assert_eq!(library.graph("around").unwrap().told().collect::<Vec<_>>(), ["ahead", "side"]);
    for stay in [false, true] {
        for angle in [-55.0f64, -30.0, 0.0, 30.0, 55.0] {
            for speed in [1.4, 2.6, 4.0] {
                let (mut world, _, hero) = stage(Animator::with_graph("mannequin", "around"));
                world.with(hero, Feet { stay, ..Feet::default() });
                let velocity = [angle.to_radians().sin() * speed, angle.to_radians().cos() * speed];
                slide(&mut world, &library, 0.5, velocity, 0.0);
                let (slid, way) = slide(&mut world, &library, 3.0, velocity, 0.0);
                let limit = if stay { 0.04 } else { 0.1 };
                assert!(slid / way < limit, "{slid} m of {way} m at {angle} degrees and {speed} m/s, stay {stay}");
            }
        }
    }
}

#[test]
fn feet_stay_where_they_stand() {
    let mut library = Library::with_mannequin();
    library.add_graph("around", "around.toml", AROUND).unwrap();
    // Turn on the spot, start and stop.
    let slid = |stay: bool| {
        let (mut world, _, hero) = stage(Animator::with_graph("mannequin", "around"));
        world.with(hero, Feet { stay, ..Feet::default() });
        let mut run = |seconds, velocity, turn| slide(&mut world, &library, seconds, velocity, turn).0;
        run(1.0, [0.0; 2], 0.0);
        let turned = run(1.0, [0.0; 2], 180.0) + run(0.8, [0.0; 2], 0.0);
        let walked = run(1.0, [0.0, 1.4], 0.0) + run(1.0, [0.0; 2], 0.0);
        // In the end it stands as the clip has it.
        let Feet { left, right, .. } = world.get(hero).unwrap();
        assert!([left, right].iter().all(|sole| f64::from(sole.away.length() as f32) < 0.15), "{left:?} {right:?}");
        (turned, walked)
    };
    let (loose, firm) = (slid(false), slid(true));
    assert!(firm.0 < 0.3 * loose.0 && firm.1 < 0.4 * loose.1, "{firm:?} of {loose:?}");
}

#[test]
fn feet_go_along_with_a_lift() {
    let (mut world, library, hero) = stage(Animator::playing("mannequin", "idle"));
    world.with(hero, Feet { stay: true, ..Feet::default() });
    let moved = Vec3::new(0.02, 0.01, 0.0);
    for _ in 0..120 {
        world.get_mut::<Transform>(hero).unwrap().position += moved;
        let height = world.get::<Transform>(hero).unwrap().position.y;
        animate(&mut world, &library, STEP);
        plant_feet_on(&mut world, &library, STEP, |_, from, _| {
            Some(Floor { point: Vec3::new(from.x, height, from.z), normal: Vec3::UP, moved })
        });
        let Feet { left, right, .. } = world.get(hero).unwrap();
        assert!([left, right].iter().all(|sole| sole.away.length() < 0.03), "{left:?} {right:?}");
    }
}

const FIGHT: &str = r#"
start = "stand"
[parameters]
strike = "trigger"
dodge = "trigger"
aim = 0.0
[states.stand]
clip = "idle"
[states.strike]
clip = "wave"
once = true
then = "stand"
walk = 0
[states.dodge]
clip = "jump"
once = true
then = "stand"
[states.die]
clip = "jump"
once = true
stays = true
[states.point]
clip = "wave"
layer = "arms"
pitch = "aim"
walk = 0.4
[layers.arms]
mask = "shoulder.r"
[[transitions]]
to = "strike"
when = "strike"
[[transitions]]
from = "strike"
to = "dodge"
when = "dodge and cancel"
[clips.wave]
windows = { hit = [0.3, 0.4], cancel = [0.7, 1.2], spark = [0.501, 0.502] }
"#;

fn fighter() -> (World, Library, Entity) {
    let mut library = Library::with_mannequin();
    library.add_graph("fight", "fight.toml", FIGHT).unwrap();
    library.check("mannequin", "fight").unwrap();
    let (mut world, _, hero) = stage(Animator::with_graph("mannequin", "fight"));
    run(&mut world, &library, 0.5);
    (world, library, hero)
}

#[test]
fn a_blow_has_windows_and_can_be_cancelled() {
    let (mut world, library, hero) = fighter();
    let act = |world: &mut World, name: &str| {
        world.get_mut::<Animator>(hero).unwrap().trigger(name);
    };
    act(&mut world, "strike");
    let mut hits = Vec::new();
    for i in 0..36 {
        run(&mut world, &library, STEP);
        assert_eq!(library.walk(animator(&world, hero)), 0.0);
        hits.extend(animator(&world, hero).is_in("hit").then_some(i));
    }
    // 0.3 to 0.4 seconds.
    assert_eq!((hits.len(), hits[0]), (6, 17), "{hits:?}");
    // Too early. The trigger is gone in the next step.
    act(&mut world, "dodge");
    run(&mut world, &library, 0.05);
    assert_eq!(animator(&world, hero).state, "strike");
    let events = run(&mut world, &library, 0.1);
    assert_eq!(events, ["cancel"]);
    act(&mut world, "dodge");
    // A window that is cut short ends too.
    assert_eq!(run(&mut world, &library, 0.1), ["cancel.end"]);
    assert_eq!(animator(&world, hero).state, "dodge");
    assert_eq!(library.walk(animator(&world, hero)), 1.0);

    let (mut world, library, hero) = fighter();
    world.get_mut::<Animator>(hero).unwrap().play_once("strike", 0.1);
    let events = run(&mut world, &library, 0.6);
    assert_eq!(events, ["hit", "hit.end", "spark", "spark.end"]);

    let wrong = FIGHT.replace("dodge and cancel", "dodge and cancle").replace("[0.3, 0.4]", "[0.4, 0.3]");
    let faults = Graph::parse("fight.toml", &wrong).unwrap_err();
    let told: Vec<String> = faults.iter().map(ToString::to_string).collect();
    assert!(told.len() == 2 && told[0].contains("cancle") && told[1].contains("`hit` ends before"), "{told:?}");
}

#[test]
fn a_steady_layer_strikes_ahead_while_the_hips_go_to_the_side() {
    let graph = |steady: bool| {
        format!(
            "[parameters]\nside = 0.0\nahead = 0.0\n[states.go]\nblend = 'side'\nblend_y = 'ahead'\n\
             clips = {{ idle = [0, 0], walk = [0, 1.4], run = [0, 4] }}\npace = ['side', 'ahead']\n\
             [layers.arms]\nmask = 'spine'\nsteady = {steady}\n"
        )
    };
    // How far the chest is turned away from where the clip has it, in degrees.
    let turned = |steady: bool| {
        let mut library = Library::with_mannequin();
        library.add_graph("go", "go.toml", &graph(steady)).unwrap();
        let (mut world, _, hero) = stage(Animator::with_graph("mannequin", "go"));
        world.get_mut::<Animator>(hero).unwrap().set("side", 1.6).set("ahead", 1.6).play_on("arms", "wave", 0.1);
        run(&mut world, &library, 1.0);
        let chest = library.bone(&world, hero, "chest").unwrap().basis.get_rotation_quaternion();
        let hips = library.bone(&world, hero, "hips").unwrap().basis.get_rotation_quaternion();
        let rig = library.rig("mannequin").unwrap();
        let clip = rig.clip("wave").unwrap();
        let pose = rig.sample(clip, 0.5);
        let bone = rig.skeleton.find("chest").unwrap();
        let wanted = pose.places(&rig.skeleton)[bone].basis.get_rotation_quaternion();
        (chest.angle_to(wanted).to_degrees(), hips.angle_to(Quat::IDENTITY).to_degrees())
    };
    let (steady, hips) = turned(true);
    assert!(hips > 30.0, "{hips}");
    assert!(steady < 3.0, "{steady}");
}

#[test]
fn a_layer_shows_only_during_some_states() {
    let mut library = Library::with_mannequin();
    let hold = "[layers.armed]\nmask = 'shoulder.r'\nstart = 'hold'\nduring = 'stand'\n\
                [states.hold]\nclip = 'wave'\nlayer = 'armed'\n";
    library.add_graph("free", "free.toml", FIGHT).unwrap();
    library.add_graph("armed", "armed.toml", &format!("{FIGHT}{hold}")).unwrap();
    // How far the hand is from where it would be without the layer.
    let hand = |graph: &str, play: &dyn Fn(&mut Animator), seconds: f64| {
        let (mut world, _, hero) = stage(Animator::with_graph("mannequin", graph));
        run(&mut world, &library, 0.5);
        play(world.get_mut::<Animator>(hero).unwrap());
        run(&mut world, &library, seconds);
        library.bone(&world, hero, "hand.r").unwrap().origin
    };
    let apart = |play: &dyn Fn(&mut Animator), seconds: f64| {
        (hand("armed", play, seconds) - hand("free", play, seconds)).length()
    };
    let dodge = |animator: &mut Animator| {
        animator.play("dodge", 0.1);
    };
    let dies = |animator: &mut Animator| {
        animator.play("die", 0.0);
    };
    assert!(apart(&|_| {}, 0.1) > 0.2);
    let dodges: Vec<_> = [0.04, 0.3].iter().map(|time| apart(&dodge, *time)).collect();
    assert!(dodges[0] > 0.01 && dodges[1] < 1e-5, "{dodges:?}");
    assert!(apart(&dies, 1.0) < 1e-5);
    // The dead let go, and hold on again when they are up.
    let (mut world, _, hero) = stage(Animator::with_graph("mannequin", "armed"));
    world.get_mut::<Animator>(hero).unwrap().play("die", 0.0);
    run(&mut world, &library, 1.0);
    world.get_mut::<Animator>(hero).unwrap().stand_up("stand", 0.1);
    run(&mut world, &library, 0.5);
    assert_eq!(animator(&world, hero).layers["armed"].state, "hold");
    let wrong = library.add_graph("wrong", "wrong.toml", &format!("{FIGHT}{}", hold.replace("'stand'", "'stend'")));
    assert!(wrong.unwrap_err()[0].to_string().contains("did you mean `stand`?"));
}

#[test]
fn a_pause_stops_one_figure_and_death_stays() {
    let (mut world, library, hero) = fighter();
    let pose = |world: &World| library.pose(world, hero).unwrap();
    world.get_mut::<Animator>(hero).unwrap().play("run", 0.1);
    run(&mut world, &library, 0.3);
    let before = (pose(&world), animator(&world, hero).playing.clone());
    world.get_mut::<Animator>(hero).unwrap().pause(5).pause(3);
    run(&mut world, &library, 5.0 * STEP);
    assert_eq!(before, (pose(&world), animator(&world, hero).playing.clone()));
    run(&mut world, &library, STEP);
    assert_ne!(before.0, pose(&world));

    // Whatever a game asks of the dead is ignored, and every layer lets go.
    let hero = world.find("hero").unwrap();
    world.get_mut::<Animator>(hero).unwrap().play_once_on("arms", "point", 0.1).reach("hand.l", Vec3::UP);
    run(&mut world, &library, 0.2);
    world.get_mut::<Animator>(hero).unwrap().play("die", 0.1);
    run(&mut world, &library, 2.0);
    let lies = library.pose(&world, hero).unwrap();
    let dead = world.get_mut::<Animator>(hero).unwrap();
    assert!(dead.down && dead.goals.is_empty() && dead.layers["arms"].state.is_empty(), "{dead:?}");
    dead.play_once("wave", 0.1).play_once_on("arms", "point", 0.1).flinch(Vec3::RIGHT, 1.0).trigger("strike");
    run(&mut world, &library, 1.0);
    assert_eq!((animator(&world, hero).state.as_str(), library.walk(animator(&world, hero))), ("die", 0.0));
    assert_eq!(library.pose(&world, hero).unwrap(), lies);
    world.get_mut::<Animator>(hero).unwrap().stand_up("stand", 0.2);
    run(&mut world, &library, 0.5);
    assert_eq!((animator(&world, hero).state.as_str(), animator(&world, hero).down), ("stand", false));
    // `play_once` goes back, but not from the dead.
    world.get_mut::<Animator>(hero).unwrap().play_once("die", 0.1);
    run(&mut world, &library, 4.0);
    assert_eq!((animator(&world, hero).state.as_str(), animator(&world, hero).down), ("die", true));
}

#[test]
fn a_game_can_ask_what_a_figure_can_do() {
    let (world, library, hero) = fighter();
    let ask = |name: &str| library.movement(animator(&world, hero), name);
    let strike = ask("strike").unwrap();
    assert!(strike.once && !strike.stays && strike.then == "stand" && strike.layer.is_empty(), "{strike:?}");
    assert!((strike.windows["hit"][0] - 0.3).abs() < 1e-6 && strike.length > 1.0, "{strike:?}");
    assert!(ask("die").unwrap().stays && ask("point").unwrap().layer == "arms");
    // A clip that no state names counts too.
    let walk = ask("walk").unwrap();
    assert_eq!((walk.once, walk.events["footstep"].len()), (false, 2), "{walk:?}");
    assert_eq!(ask("swim"), None);
}

#[test]
fn a_figure_gives_way_aims_and_holds_with_both_hands() {
    let (mut world, library, hero) = fighter();
    let bone = |world: &World, name: &str| library.bone(world, hero, name).unwrap().origin;
    let place = world.get_mut::<Transform>(hero).unwrap();
    place.rotation = Quat::from_axis_angle(Vec3::UP, 1.0);
    let (head, foot) = (bone(&world, "head"), bone(&world, "foot.l"));
    // It is pushed where the blow goes in the world, however it stands, and comes back.
    world.get_mut::<Animator>(hero).unwrap().flinch(Vec3::new(1.0, 0.0, 0.0), 1.0);
    let mut most = Vec3::ZERO;
    for _ in 0..90 {
        run(&mut world, &library, STEP);
        let gone = bone(&world, "head") - head;
        most = if gone.x > most.x { gone } else { most };
    }
    assert!(most.x > 0.1 && most.z.abs() < 0.03, "{most:?}");
    assert!(animator(&world, hero).sway.is_none());
    near(bone(&world, "head"), head, 0.03);
    near(bone(&world, "foot.l"), foot, 0.01);

    // Up to something higher: the hand rises, and the legs stay.
    world.get_mut::<Transform>(hero).unwrap().rotation = Quat::IDENTITY;
    let before = bone(&world, "chest");
    world.get_mut::<Animator>(hero).unwrap().play_on("arms", "point", 0.1).set("aim", 40.0);
    run(&mut world, &library, 0.5);
    let front = |world: &World| {
        let rig = library.rig("mannequin").unwrap();
        let chest = rig.skeleton.find("chest").unwrap();
        let rest = rig.skeleton.rest.places(&rig.skeleton)[chest].basis.get_rotation_quaternion();
        let now = library.bone(world, hero, "chest").unwrap().basis.get_rotation_quaternion();
        now * rest.inverse() * Vec3::FORWARD
    };
    let up = f64::from(front(&world).y).asin().to_degrees();
    assert!((up - 40.0).abs() < 6.0, "{up} degrees");
    assert_eq!(library.walk(animator(&world, hero)), 0.4);
    assert!((bone(&world, "chest") - before).length() < 0.15);

    // An axe in the right hand, that the left one holds too.
    let axe = world.spawn("axe");
    attach_to_bone(&mut world, axe, hero, "hand.r").unwrap();
    let attached = world.get_mut::<Attached>(axe).unwrap();
    (attached.second, attached.second_at) = ("hand.l".into(), Vec3::new(0.0, 0.05, -0.2));
    world.get_mut::<Animator>(hero).unwrap().stop_on("arms", 0.1);
    run(&mut world, &library, 0.6);
    let shaft = world.global(axe) * Vec3::new(0.0, 0.05, -0.2);
    let held = animator(&world, hero).grips["hand.l"].clone();
    assert!((shaft - bone(&world, "hand.l")).length() < 0.25 && held.now == 1.0, "{shaft:?} {held:?}");
    // Nobody holds what is gone.
    world.despawn(axe);
    run(&mut world, &library, 0.3);
    assert!(animator(&world, hero).grips.is_empty());
}

#[test]
fn other_proportions_keep_the_feet_on_the_ground() {
    let mut library = Library::with_mannequin();
    library.add_graph("around", "around.toml", AROUND).unwrap();
    let plain = {
        let (world, _, hero) = stage(Animator::new("mannequin"));
        ["head", "toe.l", "hand.l"].map(|name| library.bone(&world, hero, name).unwrap().origin)
    };
    for build in [
        Build { legs: 1.3, ..Build::default() },
        Build { legs: 0.7, head: 1.4, arms: 1.2, ..Build::default() },
        Build { height: 1.2, width: 0.9, ..Build::default() },
    ] {
        let (mut world, _, hero) = stage(Animator::new("mannequin"));
        world.with(hero, build);
        let [head, toe, hand] =
            ["head", "toe.l", "hand.l"].map(|name| library.bone(&world, hero, name).unwrap().origin);
        assert!((toe.y - plain[1].y).abs() < 0.02, "{build:?} {toe:?}");
        assert!(((head.y - plain[0].y) > 0.05) == (build.legs * build.height > 1.0), "{build:?} {head:?}");
        assert!(
            (hand.x.abs() > plain[2].x.abs()) == (build.arms * build.width * build.height > 1.0),
            "{build:?} {hand:?}"
        );

        // A hat fits the head, and a sword keeps its size.
        let [hat, sword] = [("hat", "head"), ("sword", "hand.r")].map(|(name, bone)| {
            let thing = world.spawn(name);
            attach_to_bone(&mut world, thing, hero, bone).unwrap();
            thing
        });
        world.get_mut::<Attached>(hat).unwrap().grows = true;
        animate(&mut world, &library, STEP);
        let high = (build.head * build.height) as f32;
        let fits = Vec3::new(high * build.width as f32, high, high * build.width as f32);
        near(world.get::<Transform>(hat).unwrap().scale, fits, 0.02);
        assert_eq!(world.get::<Transform>(sword).unwrap().scale, Vec3::ONE);

        // It walks as fast as it goes.
        let (mut world, _, hero) = stage(Animator::with_graph("mannequin", "around"));
        world.with(hero, build).with(hero, Feet::default());
        slide(&mut world, &library, 0.5, [0.0, 2.0], 0.0);
        let (slid, way) = slide(&mut world, &library, 3.0, [0.0, 2.0], 0.0);
        assert!(slid / way < 0.12, "{build:?}: {slid} m of {way} m");
    }
}
