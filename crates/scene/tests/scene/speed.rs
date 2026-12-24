//! How long the usual things take. Run in release:
//! `cargo test -p agentengine-scene --release --test scene speed -- --ignored --nocapture`
use super::*;
use std::fmt::Write;
use std::time::Instant;

/// The best of several, which is the one that nothing has disturbed.
fn measure(what: &str, mut run: impl FnMut()) {
    let best = (0..7).map(|_| {
        let start = Instant::now();
        run();
        start.elapsed()
    });
    println!("{what}: {:.2} ms", best.min().unwrap().as_secs_f64() * 1e3);
}

#[test]
#[ignore = "it only measures"]
fn speed() {
    let mut level = String::new();
    for i in 0..10_000 {
        let _ = match i % 4 {
            0 => writeln!(
                level,
                "[entities.wolf{i}]\nat = [{i}, 0, 1.5]\nhealth = {{ now = {} }}\nhunts = \"wolf0\"",
                i % 99
            ),
            1 => writeln!(level, "[entities.crate{i}]\nprefab = \"box\"\nat = [{i}, 0, 0]"),
            2 => writeln!(level, "[entities.gun{i}]\nprefab = \"box\"\ngun = {{ damage = {i}, paint = \"#ff8000\" }}"),
            _ => writeln!(level, "[entities.post{i}]\nat = [{i}, 2, 0]\ntransform.rotation = [0, 90, 0]\nsolid = {{}}"),
        };
    }
    let scenes = scenes(&level);
    measure("read the text of 10,000 entities", || drop(self::scenes(&level)));
    measure("read and check them", || assert_eq!(told(&self::scenes(&level), false), ""));
    measure("read, build and load them for the first time", || drop(loads(&self::scenes(&level))));
    let mut world = loads(&scenes);
    measure("load them again", || drop(loads(&scenes)));
    let mut changed = scenes.clone();
    let mut n = 0;
    measure("reload one changed line", || {
        n += 1;
        let text = level.replacen("now = 0 ", &format!("now = {n} "), 1);
        assert_eq!(changed.reload(&mut world, &Edits::new().write("scenes/level.toml", text)).unwrap().len(), 1);
    });
    measure("write them all", || drop(scenes.to_text(&world, "level").unwrap()));

    for (what, prefab, name) in [
        ("spawn 10,000 boxes without a name (1 entity)", "box", ""),
        ("spawn 10,000 boxes with a name", "box", "box"),
        ("spawn 10,000 heroes without a name (3 entities)", "hero", ""),
        ("spawn 10,000 heroes with a name", "hero", "hero"),
    ] {
        measure(what, || {
            let mut world = empty();
            for i in 0..10_000 {
                scenes.spawn(&mut world, prefab, name, Vec3::new(i as f32, 0., 0.)).unwrap();
            }
        });
    }
    let table = json!({"at": [1, 2, 3], "health": {"now": 5}});
    measure("spawn 10,000 heroes with a table of changes", || {
        let mut world = empty();
        for _ in 0..10_000 {
            scenes.spawn(&mut world, "hero", "", &table).unwrap();
        }
    });
}
