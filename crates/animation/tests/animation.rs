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

/// Two bones, and channels as `(node, path, interpolation, times, values)`.
fn rod(channels: &[(usize, &str, &str, &[f32], &[f32])], name: &str) -> Model {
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
        "nodes": [{"name": "root", "children": [1]}, {"name": "tip", "translation": [0, 1, 0]}],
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
        "a.toml:8: there is no state `og` (fix: use one of: go)",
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
