//! Heavy models are coarser from far away, and `check` tells what is wrong with one.
use super::*;

/// A ball of two metres with bumps, of `n` times `2 n` fields with two triangles each. `size` makes it larger.
fn ball(n: u32, size: f32) -> Vec<u8> {
    let (mut points, mut normals, mut corners) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..(n + 1) * (2 * n + 1) {
        let [down, around] =
            [i / (2 * n + 1), i % (2 * n + 1) % (2 * n)].map(|k| k as f32 * std::f32::consts::PI / n as f32);
        let normal = [down.sin() * around.cos(), down.cos(), down.sin() * around.sin()];
        let bump = size * (1. + 0.02 * (down * 9.).sin() * (around * 8.).sin());
        points.push(normal.map(|x| x * bump));
        normals.push(normal);
    }
    for i in 0..2 * n * n {
        let a = i / (2 * n) * (2 * n + 1) + i % (2 * n);
        corners.extend([a, a + 1, a + 2 * n + 2, a, a + 2 * n + 2, a + 2 * n + 1]);
    }
    glb(&points, &normals, &corners)
}

/// A `.glb` file with a change of its text and `more` at the end of its data, which begins at the number that `change`
/// gets.
fn changed(file: &[u8], more: &[u8], change: impl FnOnce(&mut serde_json::Value, usize)) -> Vec<u8> {
    let length = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
    let mut text = serde_json::from_slice(&file[20..20 + length]).unwrap();
    let mut data = file[20 + length + 8..].to_vec();
    data.resize(data.len().next_multiple_of(4), 0);
    change(&mut text, data.len());
    data.extend(more);
    data.resize(data.len().next_multiple_of(4), 0);
    text["buffers"][0]["byteLength"] = data.len().into();
    container(&text, &data)
}

const TWO: &str = r#"
[entities.sky]
sky = { mood = "day" }
[entities.eye]
at = [0, 0, 0]
camera = { fov = 40 }
[entities.near]
at = [-1, 0, -5]
mesh.model.file = "ball.glb"
[entities.far]
at = [30, 0, -100]
mesh.model.file = "ball.glb"
"#;

#[test]
fn each_copy_of_a_heavy_model_is_as_fine_as_it_is_near() {
    let folder = tempfile::tempdir().unwrap();
    let full = 2 * 2 * 80 * 80;
    write(folder.path(), "ball.glb", ball(80, 1.));
    write(folder.path(), "scenes/main.toml", TWO);
    let seen = |name: &str| {
        let mut host = host(folder.path());
        let picture = host.take(&with(&[])).unwrap();
        keep(&picture, name);
        assert_eq!(faults(&host), Vec::<String>::new());
        (picture, host.painter().unwrap().drawn()["triangles"].as_u64().unwrap())
    };
    let (coarse, few) = seen("levels");
    write(folder.path(), "assets.toml", "[[model]]\nfiles = [\"ball.glb\"]\nlods = false\n");
    let (fine, all) = seen("no-levels");
    // The sky is one more.
    assert_eq!(all, 2 * full + 1);
    // The one far away is 8 pixels large, and the other one 100.
    assert!(few < full * 3 / 4, "{few} of {all}");
    let off = |(a, b): (&[u8], &[u8])| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 24);
    let off = coarse.rgba.chunks(4).zip(fine.rgba.chunks(4)).filter(|pair| off(*pair)).count();
    assert!(off < 60, "{off} pixels are seen to differ");
}

#[test]
fn a_model_is_looked_over_in_the_game_and_before() {
    let folder = tempfile::tempdir().unwrap();
    write(folder.path(), "models/ball.glb", ball(80, 1.));
    write(folder.path(), "../elsewhere/ball.glb", ball(80, 1.));
    let stones = "[entities.stone]\nat = { ring = 3, radius = 4 }\nmesh.model.file = \"models/ball.glb\"\nsolid = {}\n";
    write(folder.path(), "scenes/main.toml", stones);
    let mut host = host(folder.path());
    let mut ask = |args: serde_json::Value| host.other("check", &args).unwrap();
    let text = |name: &str, answer: serde_json::Value| {
        let text = answer["model"].as_str().unwrap().to_owned();
        assert!(text.lines().count() <= 15, "{text}");
        assert!(text.contains(name) && text.contains("triangles: 25600, and ") && text.contains("2.02 m"), "{text}");
    };
    for name in ["ball", "models/ball.glb", "assets/models/ball.glb"] {
        text("assets/models/ball.glb", ask(json!({"model": name})).unwrap());
    }
    // The command line gives a whole path, as somebody has written it, and links may lead there.
    let whole = folder.path().join("assets/../assets/models/ball.glb");
    for name in [whole.canonicalize().unwrap(), whole] {
        text("assets/models/ball.glb", ask(json!({"model": name})).unwrap());
    }
    let outside = folder.path().join("elsewhere/ball.glb");
    text("not in the game yet", ask(json!({"model": outside})).unwrap());
    let left = std::fs::read_dir(folder.path().join(".x")).into_iter().flatten().flatten();
    assert_eq!(left.filter(|entry| entry.file_name().to_string_lossy().starts_with("model-")).count(), 0);
    let fault = ask(json!({"model": "bal"})).unwrap_err();
    assert!(fault.fix.contains("ball"), "{fault}");
    // Three stones cost three times as much, and are told once.
    let all = ask(json!({})).unwrap()["warnings"].clone();
    assert_eq!(all.as_array().unwrap().len(), 1, "{all}");
    assert_eq!((&all[0]["file"], &all[0]["line"]), (&json!("assets/scenes/main.toml"), &json!(4)), "{all}");
    assert!(all[0]["cause"].as_str().unwrap().contains("25600 triangles can be hit"), "{all}");
}

#[test]
fn a_warning_about_a_model_goes_when_the_game_does_what_it_says() {
    let folder = tempfile::tempdir().unwrap();
    // The figure of the engine in centimetres.
    let giant = changed(agentengine_animation::MANNEQUIN, &[], |file, _| {
        let nodes = file["nodes"].as_array_mut().unwrap();
        let below = |all: &[serde_json::Value], i: usize| {
            all.iter().any(|node| node["children"].as_array().is_some_and(|list| list.contains(&json!(i))))
        };
        let roots: Vec<usize> = (0..nodes.len()).filter(|i| !below(nodes, *i)).collect();
        nodes.push(json!({"name": "all", "scale": [100, 100, 100], "children": roots}));
        let last = nodes.len() - 1;
        file["scenes"] = json!([{"nodes": [last]}]);
    });
    write(folder.path(), "models/giant.glb", giant);
    write(folder.path(), "models/huge.glb", ball(12, 4000.));
    write(folder.path(), "models/unseen.glb", ball(12, 4000.));
    write(folder.path(), "prefabs/huge.toml", "mesh.model.file = \"huge\"\n");
    let warnings = |scene: &str, graph: &str| {
        write(folder.path(), "scenes/main.toml", scene);
        write(folder.path(), "animations/giant.toml", graph);
        host(folder.path()).other("check", &json!({})).unwrap().unwrap()["warnings"].to_string()
    };
    let scene = "[entities.giant]\nanimator = { model = \"giant\", graph = \"giant\" }\n[entities.ball]\n";
    let plain = format!("{scene}prefab = \"huge\"\n");
    let all = warnings(&plain, "start = \"walk\"\n[states.walk]\nclip = \"walk\"\n");
    assert!(all.contains("giant.glb") && all.contains("scale = 0.01") && all.contains("8000 m large"), "{all}");
    // Who knows what somebody will do with it?
    assert!(!all.contains("unseen.glb"), "{all}");
    let graph = "start = \"walk\"\n[figure]\nscale = 0.01\n[states.walk]\nclip = \"walk\"\n";
    let all = warnings(&format!("{plain}transform.scale = [0.001, 0.001, 0.001]\n"), graph);
    assert!(!all.contains(" large"), "{all}");
}

#[test]
fn a_file_from_elsewhere_is_judged_by_the_rules_of_the_game() {
    let folder = tempfile::tempdir().unwrap();
    let rgba = (0..512 * 512).flat_map(|i| [(i % 512 / 4) as u8, (i / 512 / 4) as u8, 200, 255]).collect();
    let path = folder.path().join("skin.png");
    Pixels { width: 512, height: 512, rgba }.write_png(&path).unwrap();
    let image = std::fs::read(path).unwrap();
    let robot = changed(&ball(12, 1.), &image, |file, start| {
        let views = file["bufferViews"].as_array_mut().unwrap();
        views.push(json!({"buffer": 0, "byteOffset": start, "byteLength": image.len()}));
        let last = views.len() - 1;
        file["images"] = json!([{"name": "skin", "bufferView": last, "mimeType": "image/png"}]);
        file["textures"] = json!([{"source": 0}]);
        file["materials"] = json!([{"normalTexture": {"index": 0}}]);
        file["meshes"][0]["primitives"][0]["material"] = 0.into();
    });
    write(folder.path(), "../robot.glb", robot);
    write(folder.path(), "scenes/main.toml", "[entities.eye]\ncamera = {}\n");
    let look = || {
        let answer = host(folder.path()).other("check", &json!({"model": folder.path().join("robot.glb")}));
        answer.unwrap().unwrap()["model"].as_str().unwrap().to_owned()
    };
    let text = look();
    assert!(text.contains("skin 512 x 512") && !text.contains("in blocks"), "{text}");
    write(folder.path(), "assets.toml", "[[model]]\nfiles = [\"**/*.glb\"]\ncompress = true\n");
    let text = look();
    assert!(text.contains("skin 512 x 512 in blocks"), "{text}");
    // A mistake in there is told by whoever cooks the game.
    write(folder.path(), "assets.toml", "[[model]]\nfile = \"robot.glb\"\n");
    assert!(look().contains("skin 512 x 512"));
}

#[test]
fn pictures_in_blocks_look_the_same_and_change_their_colors() {
    let folder = tempfile::tempdir().unwrap();
    let image = |file: &str, texel: fn(u32, u32) -> [u8; 4]| {
        let rgba = (0..64 * 64).flat_map(|i| texel(i % 64, i / 64)).collect();
        let path = folder.path().join("image.png");
        Pixels { width: 64, height: 64, rgba }.write_png(&path).unwrap();
        write(folder.path(), file, std::fs::read(path).unwrap());
    };
    image("leaf.png", |x, _| if x < 32 { [200, 60, 50, 255] } else { [70, 90, 160, 255] });
    // Waves with the blue that belongs to their slope.
    image("bumps.png", |x, y| {
        let lean = [x, y].map(|k| 0.5 * (k as f32 * std::f32::consts::PI / 16.).sin());
        let up = (1. - lean[0] * lean[0] - lean[1] * lean[1]).sqrt();
        [lean[0], lean[1], up, 1.].map(|k| (k * 127.5 + 127.5).round() as u8)
    });
    let material = json!({"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "roughnessFactor": 0.5},
        "normalTexture": {"index": 1}});
    let (text, data) = super::leaves::square(material);
    let mut file: serde_json::Value = serde_json::from_str(&text).unwrap();
    file["textures"] = json!([{"source": 0}, {"source": 1}]);
    file["images"] = json!([{"uri": "leaf.png"}, {"uri": "bumps.png"}]);
    write(folder.path(), "square.gltf", file.to_string());
    write(folder.path(), "square.bin", data);
    let scene = "[entities.sky]\nsky = { mood = \"day\", sun = [200, 35] }\n[entities.eye]\nat = [0, 1, 6]\n\
        camera = { fov = 30 }\n[entities.plain]\nat = [-1.3, 0, 0]\nmesh.model.file = \"square.gltf\"\n\
        [entities.other]\nat = [1.3, 0, 0]\nmesh.model.file = \"square.gltf\"\n\
        look.colors = { \"#c83c32\" = \"#30a040\" }\n";
    write(folder.path(), "scenes/main.toml", scene);
    let seen = |name: &str| {
        let mut host = host(folder.path());
        step(&mut host, 1);
        let picture = host.take(&with(&[])).unwrap();
        keep(&picture, name);
        assert_eq!(faults(&host), Vec::<String>::new());
        picture
    };
    let plain = seen("plain");
    let rule = |file: &str, how: &str| format!("[[texture]]\nfiles = [\"{file}.png\"]\ncompress = \"{how}\"\n");
    write(folder.path(), "assets.toml", rule("leaf", "color") + &rule("bumps", "normal"));
    let blocks = seen("blocks");
    let far = plain.rgba.iter().zip(&blocks.rgba).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert!(far <= 16, "{far}");
    let green = |picture: &Pixels| picture.rgba.chunks(4).filter(|p| p[1] > p[0].max(p[2]).saturating_add(30)).count();
    assert!(green(&blocks) > 2000 && green(&blocks).abs_diff(green(&plain)) < 60, "{}", green(&blocks));
}
