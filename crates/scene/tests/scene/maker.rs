//! Components that bring parts.
use super::*;

/// A row of posts, one for each letter that is no point.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
struct Fence {
    row: String,
    posts: BTreeMap<String, String>,
}

impl Maker for Fence {
    fn make(&self, parts: &mut Parts) {
        for (line, row) in self.row.lines().enumerate() {
            for (at, letter) in row.chars().enumerate().filter(|(_, letter)| *letter != '.') {
                match self.posts.get(&letter.to_string()) {
                    Some(prefab) => {
                        let table = json!({"prefab": prefab, "at": [at, 0, line]});
                        parts.add(format!("post-{line}{at}"), table, format!("posts/{letter}"));
                    }
                    None => parts.mistake(Spot::letter("row", line, at), format!("what is `{letter}`?"), "name it"),
                }
            }
        }
    }
}

fn with_fence() -> Types {
    let mut types = types();
    types.add_maker::<Fence>();
    types
}
const FENCE: &str = "fence.posts = { b = \"box\", g = \"gun\" }\n";
const LEVEL: &str = "[entities.yard]\nprefab = \"fence\"\nat = [10, 0, 0]\nfence.row = \"b.g\"\n";

fn yard(level: &str) -> Scenes {
    more(&[("prefabs/fence.toml", FENCE), ("scenes/level.toml", level)])
}
fn world(scenes: &Scenes) -> World {
    let mut world = World::with_types(with_fence());
    scenes.load(&mut world, "level").unwrap();
    world
}

#[test]
fn a_component_brings_parts() {
    // The scene can say more about them, and take one away.
    let more = "remove = [\"parts.post-01\"]\nparts.post-00.health.now = 5\nparts.post-02.gun.damage = 9\n";
    let mut scenes = yard(&(LEVEL.replace("b.g", "bbg") + more));
    let faults = scenes.check(&with_fence());
    assert!(faults.iter().all(|fault| fault.file == "prefabs/hero.toml"), "nobody asks who uses `box`: {faults:?}");
    let mut there = world(&scenes);
    assert_eq!(names(&there), "yard yard.post-00 yard.post-02 yard.post-02.sight");
    let (post, yard) = (there.find("yard.post-02").unwrap(), there.find("yard"));
    assert_eq!((there.parent(post), there.global(post).origin), (yard, Vec3::new(12., 0., 0.)));
    assert_eq!(get::<Gun>(&there, "yard.post-02").damage, 9.);

    // What lives follows the file, and only where it differs.
    let edits = Edits::new().write("scenes/level.toml", LEVEL.replace("b.g", "b.gb"));
    let changes: Vec<_> = scenes.reload(&mut there, &edits).unwrap().iter().map(|change| change.path.clone()).collect();
    assert_eq!(changes, ["yard.post-03", "yard/fence/row", "yard.post-00/health", "yard.post-02/gun/damage"]);

    // What the game has changed is written as it would be for the parts of a prefab.
    let gone = there.find("yard.post-03").unwrap();
    there.despawn(gone);
    there.get_mut::<Gun>(post).unwrap().damage = 7.;
    let written = scenes.to_text(&there, "level").unwrap();
    assert_eq!(written.notes, [""; 0]);
    assert!(scenes.reload(&mut there, &Edits::new().write(written.path, &*written.text)).unwrap().is_empty());
    assert_eq!(names(&world(&scenes)), "yard yard.post-00 yard.post-02 yard.post-02.sight", "{}", written.text);
}

#[test]
fn its_mistakes_have_a_place() {
    let wrong = "[values]\nmap = '''\n..\n.x'''\n[entities.a.fence]\nrow = \"$map\"\n[entities.b]\nfence.row = \"\"\"b.\n.y\"\"\"\n\
                 fence.posts.b = \"bax\"\n[entities.c]\nfence = { row = \"..z\" }\n";
    let faults = yard(wrong).check(&with_fence());
    let faults: Vec<_> = faults.iter().filter(|fault| fault.file.starts_with("scenes")).map(Fault::to_string).collect();
    let fault = |line: u32, cause: &str, column: u32, fix: &str| {
        format!("scenes/level.toml:{line}: {cause} (column {column}) (fix: {fix})")
    };
    assert_eq!(
        faults,
        [
            fault(4, "a/fence/row: what is `x`?", 2, "name it"),
            fault(9, "b/fence/row: what is `y`?", 2, "name it"),
            fault(10, "there is no prefab `bax`", 17, "did you mean `box`?"),
            fault(12, "c/fence/row: what is `z`?", 20, "name it"),
        ]
    );
}

#[test]
fn spawn_and_other_prefabs_have_them_too() {
    let scenes = more(&[
        ("prefabs/fence.toml", FENCE),
        ("prefabs/yard.toml", "extends = \"fence\"\nfence.row = \"bg\""),
        ("scenes/level.toml", "[entities.garden]\nparts.yard.prefab = \"yard\"\n"),
    ]);
    let mut world = world(&scenes);
    assert_eq!(names(&world), "garden garden.yard garden.yard.post-00 garden.yard.post-01 garden.yard.post-01.sight");
    // Another row makes others in place of those of the prefab.
    let yard = scenes.spawn(&mut world, "yard", "new", json!({"fence": {"row": "..b"}, "at": [0, 5, 0]})).unwrap();
    let parts: Vec<_> =
        world.children(yard).iter().map(|part| (world.label(*part), world.global(*part).origin)).collect();
    assert_eq!(parts, [("new.post-02".to_owned(), Vec3::new(2., 5., 0.))]);
    let fault = scenes.spawn(&mut world, "yard", "", json!({"fence": {"row": "b?"}})).unwrap_err();
    assert_eq!(fault.cause, "the changes of `yard`: fence/row: what is `?`?");
}

#[test]
fn the_description_tells_which_components_bring_parts() {
    let text = describe(&with_fence());
    assert!(text.contains("\nfence: Fence, which brings parts\n"), "{text}");
    assert_eq!(text.matches("brings parts").count(), 1);
}
