//! Materials with a name, on things, on figures and on land.
use super::*;
use crate::{Layer, LayerBy};
use agentengine_core::Tick;
use agentengine_land::TerrainLook;

const SCENE: &str = "\
[entities.sky]
sky = { mood = \"studio\", glow = 0 }
[entities.eye]
at = [0, 10, 0]
transform.rotation = [-90, 0, 0]
camera.ortho = 4
[entities.floor]
mesh.plane.size = [4, 4]
material = \"brick\"
";

fn png(root: &Path, file: &str, color: [u8; 3]) {
    let [r, g, b] = color;
    let folder = root.join("assets");
    std::fs::create_dir_all(&folder).unwrap();
    let picture = Pixels { width: 8, height: 8, rgba: [r, g, b, 255].repeat(64) };
    picture.write_png(folder.join(file)).unwrap();
}
fn told(host: &mut Host<Parts>) -> Vec<String> {
    host.reload().iter().map(|fault| format!("{}: {} ({})", fault.file, fault.cause, fault.fix)).collect()
}
fn middle(host: &mut Host<Parts>) -> [u8; 3] {
    let picture = host.take(&Shot::new([64, 64])).unwrap();
    picture.rgba[(32 * 64 + 32) * 4..][..3].try_into().unwrap()
}
fn is(what: &str, [r, g, b]: [u8; 3]) -> bool {
    match what {
        "red" => r > 150 && g < 90 && b < 90,
        "green" => g > 130 && r < 110 && b < 110,
        _ => b > 150 && g < 120 && r < 90,
    }
}

#[test]
fn a_name_stands_for_a_whole_material() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    png(root, "red.png", [220, 40, 40]);
    write(root, "materials/brick.toml", "texture = \"red.png\"\ntile = 2\nroughness = 0.9\nvary = \"tone\"\n");
    write(root, "materials/moss.toml", "color = \"#20c020\"\nroughness = 1\n");
    write(root, "materials/old/brick.toml", "like = \"brick\"\nover = { like = \"moss\", amount = 1 }\n");
    write(root, "scenes/main.toml", SCENE);
    let mut host = host(root);
    assert_eq!(told(&mut host), Vec::<String>::new());
    // The picture is not multiplied with the usual color, which is not quite white.
    let red = middle(&mut host);
    assert!(is("red", red), "{red:?}");

    // The state has the name alone.
    let world = &mut host.session.state.game.world;
    let floor = world.find("floor").unwrap();
    assert_eq!(*world.get::<Material>(floor).unwrap(), Material::like("brick"));
    world.insert(floor, Material::like("old/brick"));
    assert!(is("green", middle(&mut host)), "moss on top of it");
    // What is said beside the name counts, and the rest comes from the file.
    let blue = Material { color: Color::rgb(0.1, 0.1, 1.), texture: Some("checker".into()), ..Material::like("moss") };
    let whole = host.session.state.base.library.materials().whole(&blue).into_owned();
    assert_eq!((whole.color, whole.roughness, &whole.like), (blue.color, 1., &None));
    let layer = Layer { like: Some("brick".into()), by: LayerBy::Low, roughness: 0.2, ..Layer::default() };
    let own = Material { over: Some(layer), ..Material::default() };
    let whole = host.session.state.base.library.materials().whole(&own).into_owned();
    let over = whole.over.unwrap();
    assert_eq!((over.by, over.tile, over.roughness, over.texture), (LayerBy::Low, 2., 0.2, Some("red.png".into())));
    assert_eq!((whole.tile, whole.texture), (1., None));

    // A changed file is seen in the running game, and one with a mistake leaves the last good one.
    host.session.state.game.world.insert(floor, Material::like("moss"));
    write(root, "materials/moss.toml", "color = \"#1030ff\"\n");
    host.reload();
    assert!(is("blue", middle(&mut host)));
    write(root, "materials/moss.toml", "colour = \"#ff0000\"\n");
    let faults = told(&mut host);
    assert!(faults.iter().any(|text| text.contains("moss.toml") && text.contains("`color`")), "{faults:?}");
    assert!(is("blue", middle(&mut host)));
}

#[test]
fn what_is_wrong_with_a_name_is_told_with_a_way_out() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    write(root, "materials/brick.toml", "tile = 2\n");
    write(root, "materials/a.toml", "like = \"b\"\n");
    write(root, "materials/b.toml", "over = \"a\"\n");
    write(root, "materials/c.toml", "like = \"stone\"\ntile = 1\n");
    write(root, "scenes/main.toml", SCENE.replace("\"brick\"", "\"brik\""));
    let mut host = host(root);
    let faults = told(&mut host);
    for (cause, fix) in [
        ("`floor`/material: there is no material `brik`", "`brick`"),
        ("like each other: ", "by itself"),
        ("c.toml: `tile` is 1.0 as usual", "a little different"),
    ] {
        assert!(faults.iter().any(|text| text.contains(cause) && text.contains(fix)), "{cause}: {faults:#?}");
    }
    // It is told without a picture too, and once.
    (0..90).for_each(|_| host.session.step());
    let log = host.session.log(Tick(0));
    assert_eq!(log.iter().filter(|(_, line)| line.to_string().contains("`brik`")).count(), 1, "{log:?}");
    let [r, g, b] = middle(&mut host);
    assert!(r > 200 && g < 40 && b > 150, "nobody can miss it: {:?}", [r, g, b]);

    let about = |about: &str| crate::describe::describe::<Parts>(&host.session.state.base, about).unwrap();
    assert!(about("assets").contains("Materials: a, b, brick"), "{}", about("assets"));
    assert!(about("brick").contains("assets/materials/brick.toml") && about("material").contains("assets/materials"));
    // The file in the text is right.
    let text = about("materials");
    let lines = text.lines().filter_map(|line| line.strip_prefix("    ")).take_while(|line| !line.is_empty());
    let file = lines.take(6).collect::<Vec<_>>().join("\n");
    assert!(crate::library::read::<Material>("oak.toml", &file).is_ok(), "{file}");
}

#[test]
fn land_and_figures_take_a_name_too() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    png(root, "red.png", [220, 40, 40]);
    write(root, "materials/clay.toml", "texture = \"red.png\"\ntile = 3\nvary = \"turn\"\n");
    let land = "[entities.land]\nterrain = { size = [16, 16], kind = \"flat\", height = 1 }\nterrain_look = { ground = \"clay\" }\n";
    write(root, "scenes/main.toml", SCENE.split("[entities.floor]").next().unwrap().to_owned() + land);
    let mut host = host(root);
    assert_eq!(told(&mut host), Vec::<String>::new());
    let red = middle(&mut host);
    assert!(is("red", red), "{red:?}");
    let library = host.session.state.base.library.clone();
    let look =
        TerrainLook { ground: agentengine_land::Layer { size: Some(5.), ..like("clay") }, ..TerrainLook::default() };
    let [ground, path, ..] = crate::materials::of_terrain(&look, &library).layers();
    assert_eq!((ground.size, ground.texture.as_deref()), (5., Some("red.png")));
    assert!(ground.color == Color::WHITE && ground.second != ground.color && path.texture.is_none());

    let world = &mut host.session.state.game.world;
    let somebody = world.spawn("somebody");
    let model = Animator { model: "mannequin".into(), ..Animator::default() };
    world.with(somebody, model).with(somebody, Transform::at(Vec3::new(0., 1., 0.)));
    world.insert(somebody, Material::like("clay"));
    host.session.step();
    assert!(is("red", middle(&mut host)));
}
fn like(name: &str) -> agentengine_land::Layer {
    agentengine_land::Layer { like: Some(name.into()), ..Default::default() }
}
