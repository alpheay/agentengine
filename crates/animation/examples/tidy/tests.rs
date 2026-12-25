//! A file as tools leave them: in centimetres, looking to +Z, a mesh for each bone, helper bones, a key in each frame.
use crate::options::Options;
use crate::{Made, run};
use agentengine_animation::Rig;
use agentengine_assets::{Model, read_gltf};
use agentengine_core::Vec3;
use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::{Value, json};
use std::path::Path;

const BONES: [(&str, Option<usize>, [f32; 3], bool); 14] = [
    ("Rig", None, [0.0; 3], false),
    ("hips", Some(0), [0.0, 100.0, 0.0], true),
    ("spine", Some(1), [0.0, 20.0, 0.0], true),
    ("head", Some(2), [0.0, 40.0, 0.0], true),
    ("hand.l", Some(2), [60.0, 20.0, 0.0], true),
    ("hand.r", Some(2), [-60.0, 20.0, 0.0], true),
    ("upperleg.l", Some(1), [15.0, 0.0, 0.0], true),
    ("foot.l", Some(6), [0.0, -90.0, 0.0], true),
    ("toes.l", Some(7), [0.0, -5.0, 15.0], true),
    ("upperleg.r", Some(1), [-15.0, 0.0, 0.0], true),
    ("foot.r", Some(9), [0.0, -90.0, 0.0], true),
    ("toes.r", Some(10), [0.0, -5.0, 15.0], true),
    ("IK-foot.l", Some(0), [15.0, 10.0, 0.0], false),
    ("1H_Sword", Some(5), [0.0; 3], true),
];

/// `clips` have the legs swinging to and fro. The rest is held still by a key in each frame.
fn write(folder: &Path, name: &str, clips: &[&str]) -> String {
    let mut data: Vec<u8> = Vec::new();
    let (mut views, mut accessors) = (vec![], vec![]);
    let mut add = |bytes: &[u8], kind: u32, shape: &str, count: usize| {
        views.push(json!({"buffer": 0, "byteOffset": data.len(), "byteLength": bytes.len()}));
        data.extend(bytes);
        data.resize(data.len().next_multiple_of(4), 0);
        accessors.push(json!({"bufferView": views.len() - 1, "componentType": kind, "type": shape, "count": count}));
        views.len() - 1
    };
    let floats = |list: &[f32]| -> Vec<u8> { list.iter().flat_map(|n| n.to_le_bytes()).collect() };

    // A box of 10 cm. The left side of the body has the first half of the picture, the right side the other.
    let corners: Vec<[f32; 3]> = (0..8).map(|i| [0, 1, 2].map(|k| if i >> k & 1 == 1 { 5.0 } else { -5.0 })).collect();
    let faces: Vec<u8> =
        [0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6, 1, 3, 5, 3, 7, 5]
            .iter()
            .flat_map(|n: &u16| n.to_le_bytes())
            .collect();
    let (points, faces) = (add(&floats(corners.as_flattened()), 5126, "VEC3", 8), add(&faces, 5123, "SCALAR", 36));
    let uvs = [0.25, 0.75].map(|u| add(&floats(&[u, 0.5].repeat(8)), 5126, "VEC2", 8));
    let mesh = |uv: usize| json!({"primitives": [{"attributes": {"POSITION": points, "TEXCOORD_0": uv}, "indices": faces, "material": 0}]});

    let mut animations = Vec::new();
    for clip in clips {
        let times: Vec<f32> = (0..=30).map(|i| i as f32 / 30.0).collect();
        let input = add(&floats(&times), 5126, "SCALAR", 31);
        let (mut channels, mut samplers) = (vec![], vec![]);
        for (bone, (name, ..)) in BONES.iter().enumerate().skip(1) {
            let side = if name.ends_with(".l") { 1.0 } else { -1.0 };
            let swing = |t: &f32| {
                let angle =
                    if name.starts_with("upperleg") { side * (t * std::f32::consts::TAU).sin() * 0.4 } else { 0.0 };
                [(angle / 2.0).sin(), 0.0, 0.0, (angle / 2.0).cos()]
            };
            let turns: Vec<f32> = times.iter().flat_map(swing).collect();
            let output = add(&floats(&turns), 5126, "VEC4", 31);
            samplers.push(json!({"input": input, "output": output}));
            channels.push(json!({"sampler": samplers.len() - 1, "target": {"node": bone, "path": "rotation"}}));
        }
        animations.push(json!({"name": clip, "channels": channels, "samplers": samplers}));
    }

    let half = |x: u32, _| if x < 128 { Rgba([200, 40, 40, 255]) } else { Rgba([40, 60, 200, 255]) };
    let mut picture = std::io::Cursor::new(Vec::new());
    RgbaImage::from_fn(256, 256, half).write_to(&mut picture, ImageFormat::Png).unwrap();
    std::fs::write(folder.join("atlas.png"), picture.into_inner()).unwrap();
    let node = |i: usize| -> Value {
        let (name, _, at, seen) = BONES[i];
        let children: Vec<usize> = (0..BONES.len()).filter(|k| BONES[*k].1 == Some(i)).collect();
        let mut node = json!({"name": name, "translation": at});
        if !children.is_empty() {
            node["children"] = json!(children);
        }
        if seen {
            node["mesh"] = json!(if at[0] < 0.0 { 1 } else { 0 });
        }
        node
    };
    let file = json!({
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
        "nodes": (0..BONES.len()).map(node).collect::<Vec<_>>(),
        "meshes": [mesh(uvs[0]), mesh(uvs[1])],
        "materials": [{"name": "atlas", "doubleSided": true, "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
        "textures": [{"source": 0}], "images": [{"uri": "atlas.png"}],
        "animations": animations, "accessors": accessors, "bufferViews": views,
        "buffers": [{"uri": format!("{name}.bin"), "byteLength": data.len()}],
    });
    std::fs::write(folder.join(format!("{name}.bin")), data).unwrap();
    let path = folder.join(format!("{name}.gltf"));
    std::fs::write(&path, file.to_string()).unwrap();
    path.display().to_string()
}

fn options(arguments: &[&str]) -> Options {
    Options::of(&arguments.iter().map(|text| (*text).to_owned()).collect::<Vec<_>>()).unwrap()
}

fn model(made: &Made, i: usize) -> Model {
    let (path, bytes) = &made.files[i];
    read_gltf(&path.display().to_string(), bytes, |_| None).unwrap().model
}

#[test]
fn a_file_becomes_small_and_stays_what_it_was() {
    let folder = tempfile::tempdir().unwrap();
    let file = write(folder.path(), "body", &["Walking_A", "T-Pose"]);
    let old =
        read_gltf("body.gltf", &std::fs::read(&file).unwrap(), |name| std::fs::read(folder.path().join(name)).ok());
    let old = Rig::of(&old.unwrap().model);
    let toml = folder.path().join("body.toml");
    let text = "height = 1.65\nerror = 5\ntexture = 32\nfootsteps = true\nclips = { walk = \"Walking_A\" }\n\
        parts = { sword = \"1H_Sword\" }\ncolors = { left = \"#c82828\", right = \"#283cc8\" }";
    std::fs::write(&toml, text).unwrap();
    let made = run(&options(&[&toml.display().to_string(), &file, "--out", "out/body.glb"])).unwrap();
    let new = model(&made, 0);
    let rig = Rig::of(&new);

    // 1.65 m from the soles to the top of the head, which looks to -Z now.
    let foot = |rig: &Rig, clip: &str, time: f32| {
        let pose = rig.sample(rig.clip(clip).unwrap(), time);
        pose.places(&rig.skeleton)[rig.skeleton.find("foot.l").unwrap()].origin
    };
    let scale = 0.01;
    for i in 0..=100 {
        let time = i as f32 / 100.0;
        let (a, b) = (foot(&old, "Walking_A", time), foot(&rig, "walk", time));
        let a = Vec3::new(-a.x, a.y, -a.z) * scale;
        assert!((a - b).length() < 0.005, "{a:?} is not {b:?} at {time}");
    }
    assert!((rig.skeleton.facing().unwrap() - Vec3::FORWARD).length() < 1e-3);

    // One clip of two with far fewer keys than 13 x 31, one mesh with a material for each colour, and no helper.
    assert_eq!(new.animations.iter().map(|clip| &*clip.name).collect::<Vec<_>>(), ["walk"]);
    let events: Vec<&str> = rig.clip("walk").unwrap().events.iter().map(|event| &*event.name).collect();
    assert_eq!(events, ["footstep", "footstep"], "{}", made.report);
    let (_, keys) = rig.clip("walk").unwrap().size();
    assert!(keys < 50, "{keys} keys");
    let mut names: Vec<&str> = new.materials.iter().map(|material| &*material.name).collect();
    names.sort_unstable();
    assert_eq!((new.meshes.len(), names), (1, vec!["left", "right"]));
    assert!(rig.skeleton.find("IK-foot.l").is_none() && rig.skeleton.find("1H_Sword").is_none());

    // The sword is a file of its own, around the hand that holds it.
    let sword = model(&made, 1);
    assert!(made.files[1].0.ends_with("sword.glb") && sword.animations.is_empty());
    assert_eq!((sword.vertices, sword.materials.len()), (8 * 3, 1), "{}", made.report);
    assert!(made.report.contains("attached = { bone = \"hand.r\" }"), "{}", made.report);
    let size: usize = made.files.iter().map(|(_, bytes)| bytes.len()).sum();
    assert!(size < 20_000, "{size} bytes, {}", made.report);

    // What a skin bends hangs on the bone that moves most of it, or the first of these, and has its origin there.
    let again = folder.path().join("again.glb");
    std::fs::write(&again, &made.files[0].1).unwrap();
    let made = run(&options(&[&again.display().to_string(), "--out", "out/bare.glb", "--parts.all", "body"])).unwrap();
    assert!(made.report.contains("attached = { bone = \"hips\" }"), "{}", made.report);
    let all = model(&made, 1);
    let highest =
        all.meshes[0].surfaces.iter().flat_map(|surface| all.points(surface)).map(|p| p.y).fold(0.0, f32::max);
    let hips = rig.skeleton.rest.places(&rig.skeleton)[rig.skeleton.find("hips").unwrap()].origin;
    assert!((f64::from(highest) + f64::from(hips.y) - 1.65).abs() < 2e-3, "{highest} above {hips:?}");

    // Without its clips the same file is a thing, of which one half of the picture can be a file of its own.
    let half = ["--motion", "false", "--apart.gem", "#3040d0"];
    let made = run(&options(&[&[&*file, "--out", "out/thing.glb"], &half[..]].concat())).unwrap();
    let triangles =
        |i: usize| model(&made, i).meshes[0].surfaces.iter().map(|surface| surface.indices / 3).sum::<u32>();
    assert!(made.files[1].0.ends_with("gem.glb") && triangles(0) + triangles(1) == 12 * 12, "{}", made.report);
    let left = model(&made, 1).meshes[0].surfaces[0].clone();
    assert!(model(&made, 1).points(&left).iter().all(|p| p.x > 5.0), "{}", made.report);
    let both = |made: &Made| model(made, 0).finishes.iter().any(|finish| finish.double_sided);
    let one = run(&options(&[&[&*file, "--out", "out/thing.glb", "--one_side", "true"], &half[..]].concat())).unwrap();
    assert!(both(&made) && !both(&one));
    let fault = run(&options(&[&*file, "--out", "out/thing.glb", "--apart.gem", "#3040d0"])).err().unwrap();
    assert!(fault.to_string().contains("without bones"), "{fault}");
}

#[test]
fn many_models_can_share_one_picture() {
    let folder = tempfile::tempdir().unwrap();
    let file = write(folder.path(), "wall", &[]);
    let made =
        |more: &[&str]| run(&options(&[&[&*file, "--out", "assets/models/castle/wall.glb"], more].concat())).unwrap();
    let shared = made(&["--share", "assets/textures/castle.webp"]);
    let (path, picture) = &shared.files[1];
    assert_eq!(path, Path::new("assets/textures/castle.webp"));
    assert!(shared.files[0].1.len() + picture.len() <= made(&[]).files[0].1.len() + 64, "it is not inside too");
    // The name leads from the one to the other.
    let ask = |name: &str| (name == "assets/textures/castle.webp").then(|| picture.clone());
    let read = read_gltf("assets/models/castle/wall.glb", &shared.files[0].1, ask).unwrap();
    assert_eq!(read.model.materials[0].image.as_deref(), Some("assets/textures/castle.webp"));
}

#[test]
fn clips_of_many_files_become_one_and_mistakes_are_told() {
    let folder = tempfile::tempdir().unwrap();
    let (a, b) = (write(folder.path(), "a", &["walk"]), write(folder.path(), "b", &["run", "wave"]));
    let all = [&*a, &b, "--out", "person.glb", "--shapes", "false", "--scale", "0.01"];
    let made = run(&options(&all)).unwrap();
    let new = model(&made, 0);
    let names: Vec<&str> = new.animations.iter().map(|clip| &*clip.name).collect();
    assert_eq!((names, new.meshes.len(), new.materials.len()), (vec!["walk", "run", "wave"], 0, 0), "{}", made.report);

    let fault = |more: &[&str]| run(&options(&[&all[..], more].concat())).err().unwrap().to_string();
    assert!(fault(&["--clips.go", "wlak"]).contains("`walk`"));
    assert!(fault(&["--drop", "haed"]).contains("`head`"));
    let arguments = ["a.glb", "--out", "b.glb", "--heigth", "2"].map(str::to_owned);
    let told = Options::of(&arguments).unwrap_err();
    assert!(told[0].to_string().contains("height"), "{told:?}");
}
