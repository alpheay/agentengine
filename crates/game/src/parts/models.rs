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
    write(folder.path(), "models/huge.glb", ball(12, 4000.));
    write(folder.path(), "../elsewhere/ball.glb", ball(80, 1.));
    write(folder.path(), "scenes/main.toml", "[entities.ball]\nmesh.model.file = \"models/ball.glb\"\n");
    let mut host = host(folder.path());
    let mut ask = |args: serde_json::Value| host.other("check", &args).unwrap();
    // Only the one that cannot be meant is worth a line, although nothing shows it.
    let all = ask(json!({})).unwrap();
    let warnings = all["warnings"].to_string();
    assert!(warnings.contains("huge.glb") && warnings.contains("8000 m large"), "{warnings}");
    assert!(!warnings.contains("ball.glb"), "{warnings}");
    let text = |name: &str, answer: serde_json::Value| {
        let text = answer["model"].as_str().unwrap().to_owned();
        assert!(text.lines().count() <= 15, "{text}");
        assert!(text.contains(name) && text.contains("triangles: 25600, and ") && text.contains("2.02 m"), "{text}");
    };
    for name in ["ball", "models/ball.glb", "assets/models/ball.glb"] {
        text("assets/models/ball.glb", ask(json!({"model": name})).unwrap());
    }
    let outside = folder.path().join("elsewhere/ball.glb");
    text("not in the game yet", ask(json!({"model": outside})).unwrap());
    let left = std::fs::read_dir(folder.path().join(".x")).into_iter().flatten().flatten();
    assert_eq!(left.filter(|entry| entry.file_name().to_string_lossy().starts_with("model-")).count(), 0);
    let fault = ask(json!({"model": "bal"})).unwrap_err();
    assert!(fault.fix.contains("ball"), "{fault}");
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
