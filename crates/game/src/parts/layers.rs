//! Particles in a flat world: between its layers, with and without lamps, and in front of a scene in space.
use super::*;

/// One large square that stays.
const FLAG: &str =
    "[emitters.a]\nburst = 1\nspeed = 0\nlifetime = 9\nsize = 4\nalpha = 1\ntexture = \"square\"\ncolor = \"red\"";

/// Green everywhere on layer 0, and blue to the right of the middle on layer 2.
const CARDS: &str = r##"
[entities.floor]
at = [0, 0]
shape2 = { form.rect.size = [40, 40], fill = "#00ff00" }
[entities.front]
at = [5, 0]
shape2 = { form.rect.size = [10, 10], fill = "#0000ff", layer = 2 }
[entities.flag]
at = [0, 0]
"##;

fn flagged(scene: &str) -> (tempfile::TempDir, Host<Parts>) {
    let folder = tempfile::tempdir().unwrap();
    write(folder.path(), "scenes/main.toml", scene);
    write(folder.path(), "effects/flag.toml", FLAG);
    let mut host = host(folder.path());
    step(&mut host, 10);
    (folder, host)
}
/// The colours to the left and to the right of the middle, both within the square.
fn colors(host: &mut Host<Parts>, name: &str) -> [[u8; 3]; 2] {
    step(host, 1);
    let picture = host.take(&with(&[])).unwrap();
    keep(&picture, &format!("layers-{name}"));
    assert_eq!(faults(host), Vec::<String>::new(), "{name}");
    let middle = SMALL[1] / 2 * SMALL[0] + SMALL[0] / 2;
    [middle - 20, middle + 20].map(|at| [0, 1, 2].map(|c| picture.rgba[at as usize * 4 + c]))
}
const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const BLACK: [u8; 3] = [0, 0, 0];

#[test]
fn particles_lie_between_the_layers_of_a_flat_world() {
    let camera = "[entities.eye]\nat = [0, 0]\ncamera2 = { height = 10 }";
    let retro =
        "[entities.eye]\nat = [0, 0]\ncamera2 = { height = 10, pixel_perfect = \"retro\", pixels_per_unit = 8 }";
    for (name, camera, dark) in [("plain", camera, false), ("retro", retro, false), ("dark", camera, true)] {
        let night = if dark { "\n[entities.night]\nambient2 = { energy = 0 }" } else { "" };
        let (_folder, mut host) = flagged(&format!("{CARDS}emitter.effect = \"flag\"\n{camera}{night}"));
        let mut look = |layer: Option<i32>| {
            let world = &mut host.session.state.game.world;
            let flag = world.find("flag").unwrap();
            world.get_mut::<Emitter>(flag).unwrap().layer = layer;
            colors(&mut host, name)
        };
        // They glow in the dark. What is over them covers them there too.
        let [green, blue] = if dark { [BLACK; 2] } else { [GREEN, BLUE] };
        assert_eq!(look(None), [RED, RED], "{name}: over everything");
        assert_eq!(look(Some(0)), [RED, blue], "{name}: over the floor");
        assert_eq!(look(Some(1)), [RED, blue], "{name}: a layer without anything");
        assert_eq!(look(Some(2)), [RED, RED], "{name}: over both");
        assert_eq!(look(Some(-1)), [green, blue], "{name}: under both");
    }
}

#[test]
fn flat_particles_are_drawn_over_a_scene_in_space() {
    let space = r#"
        [entities.view]
        at = [0, 0, 8]
        camera = {}
        [entities.box]
        at = [0, 0, 0]
        mesh.box.size = [30, 30, 1]
        [entities.eye]
        at = [0, 0]
        camera2 = { height = 10 }
        [entities.flag]
        at = [0, 0]
        emitter.effect = "flag"
        "#;
    let (_folder, mut host) = flagged(space);
    assert_eq!(colors(&mut host, "space"), [RED; 2]);
    // Without a camera for the flat world nobody sees them, and that is told.
    let (_folder, host) = flagged(&space.replace("camera2 = { height = 10 }", ""));
    assert!(
        faults(&host).iter().any(|text| text.contains("`flag`") && text.contains("camera2")),
        "{:?}",
        faults(&host)
    );
}
