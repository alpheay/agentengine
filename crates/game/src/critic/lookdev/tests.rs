//! A small game with a sky, a floor and a player, and the same without light, as a silhouette or in other colors.
use super::*;
use crate::prelude::*;
use std::fs;

#[derive(Clone, Reflect)]
struct Yard {
    world: World,
    /// The game turns up its own light.
    burns: bool,
}
impl Game for Yard {
    const NAME: &str = "yard";
    type Command = ();
    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.load("yard")?;
        // The game turns it down once, and never again.
        if world.find("dusk").is_some() {
            let (sky, _) = world.first::<Sky>().unwrap();
            world.get_mut::<Sky>(sky).unwrap().exposure = -2.;
        }
        Ok(Self { burns: world.find("fire").is_some(), world })
    }
    fn step(&mut self, _: &mut Step<()>) {
        if self.burns {
            let (sky, _) = self.world.first::<Sky>().unwrap();
            self.world.get_mut::<Sky>(sky).unwrap().exposure = -2.;
        }
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

/// A teal floor and a sand wall behind the player, under a low sun.
const SCENE: &str = r##"
[entities.sky]
sky.mood = "day"
sky.sun = [35, 140]
sky.ambient = 1
[entities.eye]
camera = { fov = 50 }
at = [0, 2, 9]
[entities.floor]
at = [0, -0.5, 0]
mesh.box.size = [40, 1, 40]
material.color = "#227c7c"
[entities.wall]
at = [0, 3, -6]
mesh.box.size = [40, 6, 1]
material.color = "#d8bf8c"
[entities.player]
at = [0, 1, 3]
mesh.box.size = [0.8, 2, 0.8]
material.color = "#30203a"
"##;

/// The game in a folder of its own, with a file of limits.
fn yard(scene: &str, limits: &str) -> (tempfile::TempDir, Play<Yard>) {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir_all(folder.path().join("assets/scenes")).unwrap();
    fs::write(folder.path().join("assets/scenes/yard.toml"), scene).unwrap();
    fs::write(folder.path().join(FILE), limits).unwrap();
    let mut play = Play::<Yard>::in_folder(folder.path(), 1, Some("yard")).unwrap();
    play.step(2);
    (folder, play)
}
/// Write what was told into the scene, as somebody would, and begin again.
fn follow(folder: &Path, look: &Lookdev) -> Lookdev {
    assert!(!look.changes.is_empty(), "{look}");
    let file = folder.join("assets/scenes/yard.toml");
    for change in &look.changes {
        let text = fs::read_to_string(&file).unwrap();
        let (path, line) = change.place.split_once(':').unwrap();
        assert_eq!(path, "assets/scenes/yard.toml");
        let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
        let at = line.parse::<usize>().unwrap();
        let new = format!("{} = {}", change.field, change.value);
        if lines[at - 1].starts_with(&change.field) {
            lines[at - 1] = new;
        } else {
            assert!(lines[at - 1].starts_with("sky."), "{look}");
            lines.insert(at, new);
        }
        fs::write(&file, lines.join("\n")).unwrap();
    }
    let mut play = Play::<Yard>::in_folder(folder, 1, Some("yard")).unwrap();
    play.step(2);
    play.lookdev().unwrap()
}
fn told(faults: &[Fault]) -> String {
    faults.iter().map(Fault::to_string).collect::<Vec<_>>().join("\n")
}
fn find<'a>(look: &'a Lookdev, limit: &str) -> &'a Check {
    look.checks.iter().find(|check| check.limit == limit).unwrap()
}

#[test]
fn a_light_that_is_told_makes_it_right() {
    // From behind the wall, so that a shadow is seen.
    let toned = SCENE.replace("ambient = 1", "ambient = 1\nsky.tone = \"agx\"").replace("[35, 140]", "[35, 40]");
    let dark = SCENE.replace("ambient = 1", "ambient = 1\nsky.exposure = -2");
    let burnt = toned.replace("ambient = 1", "ambient = 1\nsky.exposure = 3");
    // As in space, where nothing else fills the shadows.
    let filled = toned.replace("ambient = 1", "ambient = 22\nsky.exposure = -6");
    for (name, scene, limits, fields) in [
        ("without a tone", &dark, "brightness = [0.4, 0.5]", vec!["sky.exposure"]),
        ("with a tone", &toned, "brightness = [0.2, 0.25]", vec!["sky.exposure"]),
        ("burnt out", &burnt, "clipped_bright = 0.001\nbrightness = [0.3, 0.7]", vec!["sky.exposure"]),
        ("deep shadows", &toned, "key_to_fill = [2, 3]", vec!["sky.ambient"]),
        ("a flat light", &toned.replace("ambient = 1", "ambient = 6"), "key_to_fill = [4, 9]", vec!["sky.ambient"]),
        ("much light from everywhere", &filled, "brightness = [0.4, 0.5]", vec!["sky.exposure"]),
        (
            "and as flat as it shall be",
            &filled,
            "brightness = [0.4, 0.5]\nkey_to_fill = [1.4, 1.7]",
            vec!["sky.exposure"],
        ),
        ("both", &toned, "key_to_fill = [2, 3]\nbrightness = [0.25, 0.3]", vec!["sky.ambient", "sky.exposure"]),
    ] {
        let (folder, mut play) = yard(scene, limits);
        let hash = play.hash();
        let look = play.lookdev().unwrap();
        assert!(!look.is_good(), "{name}: {look}");
        assert_eq!(
            look.changes.iter().map(|change| change.field.as_str()).collect::<Vec<_>>(),
            fields,
            "{name}: {look}"
        );
        assert_eq!(play.hash(), hash, "the game itself is as it was");
        let after = follow(folder.path(), &look);
        assert!(after.is_good(), "{name}: {look}\n{after}");
        assert_eq!(after.checks, look.tried, "{name}: it was tried as it is");
        assert_eq!(after.to_string().lines().count(), 1, "{after}");
    }
}

/// In the dark nobody sees the player, and that is no reason to paint them.
#[test]
fn what_the_new_light_mends_needs_no_other_change() {
    let dark = SCENE.replace("ambient = 1", "ambient = 1\nsky.exposure = -5");
    let limits = "brightness = [0.4, 0.5]\ncontrast = 0.15";
    let (_folder, mut play) = yard(&dark, limits);
    let look = play.lookdev().unwrap();
    let check = find(&look, "contrast");
    assert!(!check.good && check.fix.contains("the light above mends it"), "{look}");
    assert!(look.tried.iter().all(|check| check.good) && look.to_string().contains("sky.exposure = "), "{look}");
    // What stays wrong is told with the colors that are seen then, and not with black before black.
    let (_folder, mut play) = yard(&dark.replace("#30203a", "#d8bf8c"), limits);
    let look = play.lookdev().unwrap();
    let fix = &find(&look, "contrast").fix;
    assert!(fix.starts_with("in the light above: make `player`") && !fix.contains("black"), "{look}");
}

#[test]
fn where_no_light_helps_it_says_why() {
    let toned = SCENE.replace("ambient = 1", "ambient = 1\nsky.tone = \"agx\"");
    let (_folder, mut play) =
        yard(&toned, "brightness = [0.6, 0.7]\nclipped_bright = 0\nclipped_dark = 0\nkey_to_fill = [500, 900]");
    let look = play.lookdev().unwrap();
    let ratio = find(&look, "key_to_fill");
    assert!(ratio.fix.contains("`sky.sun`") && ratio.what.contains("flat"), "{look}");
    // With too deep a shadow it is the other end that counts, and by night the lamp is what makes it.
    let bright = SCENE.replace("ambient = 1", "ambient = 1\nsky.sun_energy = 200").replace("[35, 140]", "[35, 0]");
    let lamp = "[entities.lamp]\nat = [-12, 4, 6]\nlight = { energy = 900, range = 14 }\n";
    let night = format!("{}{lamp}", SCENE.replace("\"day\"", "\"night\"").replace("ambient = 1", "ambient = 0.2"));
    for (scene, fix) in [(&bright, "Turn the sun (`sky.sun`) so that less"), (&night, "`light.energy`")] {
        let (_folder, mut play) = yard(scene, "key_to_fill = [1.5, 3]");
        let look = play.lookdev().unwrap();
        let ratio = find(&look, "key_to_fill");
        assert!(ratio.fix.contains("even with 10 the light is") && ratio.what.contains("deep"), "{look}");
        assert!(ratio.fix.contains(fix), "{look}");
    }
    // The code has the last word, and the file none.
    let (_folder, mut play) = yard(&format!("{toned}[entities.fire]\nat = [0, 0, 0]\n"), "brightness = [0.4, 0.5]");
    let look = play.lookdev().unwrap();
    assert!(look.changes[0].place.contains("the code"), "{look}");
    let once = toned.replace("ambient = 1", "ambient = 1\nsky.exposure = 0.5");
    let (_folder, mut play) = yard(&format!("{once}[entities.dusk]\nat = [0, 0, 0]\n"), "brightness = [0.4, 0.5]");
    let look = play.lookdev().unwrap();
    let place = &look.changes[0].place;
    assert!(place.contains("the code") && place.contains("assets/scenes/yard.toml:6"), "{look}");
    // Without a sky the light is that of a studio, and the answer says where one goes.
    let bare = SCENE.replace("sky.", "# sky.");
    let (_folder, mut play) = yard(&bare, "brightness = [0.1, 0.2]");
    let look = play.lookdev().unwrap();
    assert!(look.changes[0].place.contains("a new `[entities.sky]` of assets/scenes/yard.toml"), "{look}");
}

#[test]
fn the_player_has_to_stand_out_along_the_outline() {
    let (_folder, mut play) = yard(SCENE, "contrast = 0.15");
    let look = play.lookdev().unwrap();
    assert!(look.is_good(), "{look}");
    // The colors of the wall, which nearly all of the player stands before.
    let hidden = SCENE.replace("#30203a", "#d8bf8c");
    let (_folder, mut play) = yard(&hidden, "contrast = 0.15");
    let look = play.lookdev().unwrap();
    let check = find(&look, "contrast");
    assert!(!check.good && check.what.contains("`player`") && check.what.contains("`wall`"), "{look}");
    assert!(check.fix.contains("darker"), "{look}");
    // Whoever is not there cannot be measured, and that is no success.
    let (_folder, mut play) = yard(&SCENE.replace("at = [0, 1, 3]", "at = [0, 1, 30]"), "contrast = 0.15");
    let look = play.lookdev().unwrap();
    assert!(!look.is_good() && find(&look, "contrast").value.is_none(), "{look}");
}

#[test]
fn a_palette_in_words_tells_what_is_missing_and_what_is_too_much() {
    let words = "others = 0.1\n[palette]\nteal = [0.3, 0.7]\nsand = [0.1, 0.5]\nsteel-blue = [0.1, 0.4]\n";
    let (_folder, mut play) = yard(SCENE, words);
    let look = play.lookdev().unwrap();
    assert!(look.is_good(), "{look}");
    let (_folder, mut play) = yard(&SCENE.replace("#d8bf8c", "#c02020"), &format!("{words}red = [0.001, 0.05]\n"));
    let look = play.lookdev().unwrap();
    let [red, sand, teal] = ["palette.red", "palette.sand", "palette.teal"].map(|limit| find(&look, limit));
    assert!(!red.good && red.what.contains("too much red: `wall`"), "{look}");
    assert!(!sand.good && sand.what.contains("no sand") && teal.good, "{look}");
    let (_folder, mut play) = yard(&SCENE.replace("#d8bf8c", "#c02020"), words);
    let look = play.lookdev().unwrap();
    let others = find(&look, "others");
    assert!(!others.good && others.what.contains("`wall` 0.") && others.what.contains("(red #"), "{look}");
}

#[test]
fn a_file_from_a_still_holds_for_the_game_it_shows() {
    let (folder, mut play) = yard(&SCENE.replace("ambient = 1", "ambient = 1\nsky.tone = \"agx\""), "contrast = 0.1");
    assert!(play.mistakes().is_empty());
    let still = folder.path().join("still.png");
    play.shot(&still).unwrap();
    let made = |play: &mut Play<Yard>| {
        let args = json!({"from": still.to_str().unwrap(), "still": "still.png", "script": "step 2"});
        play.host.critic_verb(&args).unwrap()["text"].as_str().unwrap().to_owned()
    };
    let text = made(&mut play);
    fs::write(folder.path().join(FILE), &text).unwrap();
    assert_eq!(play.mistakes(), []);
    let sheet = folder.path().join("sheet.png");
    let told = play.host.critic_verb(&json!({"look": true, "sheet": sheet.to_str().unwrap()})).unwrap();
    assert!(told["good"] == true && told["checks"].as_array().unwrap().len() >= 6, "{text}\n{told}");
    assert_eq!(told["stills"][0]["file"], "still.png");
    assert_eq!(play.host.critic_verb(&json!({"limits": true})).unwrap()["script"], "step 2");
    // The still on the left, the game on the right.
    let sheet = Pixels::read_png(sheet).unwrap();
    assert_eq!(sheet.width, 1304);
    let half =
        |from: u32| (0..360).flat_map(|y| (0..640).map(move |x| (y * 1304 + x + from) * 4)).collect::<Vec<u32>>();
    let differ = half(8)
        .into_iter()
        .zip(half(656))
        .filter(|(a, b)| sheet.rgba[*a as usize].abs_diff(sheet.rgba[*b as usize]) > 8);
    assert!(differ.count() < 640 * 360 / 50);
}

#[test]
fn all_that_is_wrong_in_the_file_is_told_at_once() {
    let text = "brightnes = [0, 1]\nstills = [\"stil.png\"]\nkey_to_fill = [5, 2]\nclipped_dark = 3\n\
                [palette]\nteel = [0, 1]\n\"#zz\" = [0, 1]\n[scenes.yrd]\ncontrast = 2\n";
    let (folder, mut play) = yard(SCENE, text);
    fs::write(folder.path().join("still.png"), "").unwrap();
    let faults = play.mistakes();
    let has = |line: u32, cause: &str, fix: &str| {
        let found = faults
            .iter()
            .any(|one| one.file == FILE && one.line == line && one.cause.contains(cause) && one.fix.contains(fix));
        assert!(found, "{line} {cause} {fix}\n{}", told(&faults));
    };
    has(1, "brightnes", "`brightness`");
    has(2, "`stil.png`", "`still.png`");
    has(3, "5 is more than 2", "");
    has(4, "3 is out of range", "0 to 1");
    has(6, "`teel`", "`teal`");
    has(7, "`#zz`", "#rrggbb");
    has(8, "`yrd`", "`yard`");
    has(9, "2 is out of range", "");
    assert_eq!(faults.len(), 8, "{}", told(&faults));
    assert!(play.lookdev().unwrap_err().to_string().contains("teel"));
    fs::write(folder.path().join(FILE), "").unwrap();
    assert!(play.mistakes()[0].cause.contains("nothing yet"));
    fs::remove_file(folder.path().join(FILE)).unwrap();
    assert!(play.mistakes().is_empty() && play.lookdev().unwrap_err().fix.contains("--from"));
}

/// The one of a scene counts there, and `contrast = 0` is no limit.
#[test]
fn a_scene_has_its_own_limits() {
    let text = "brightness = [0.9, 1]\ncontrast = 0.9\n[scenes.yard]\nbrightness = [0, 1]\ncontrast = 0\n";
    let (folder, mut play) = yard(SCENE, text);
    let look = play.lookdev().unwrap();
    assert!(look.is_good() && look.checks.len() == 1 && look.scene == "yard", "{look}");
    // Also when nobody has asked for it, because the game begins there.
    fs::write(folder.path().join(FILE), format!("{text}script = \"step 7\"\n")).unwrap();
    let mut play = Play::<Yard>::in_folder(folder.path(), 1, None).unwrap();
    play.step(2);
    let look = play.lookdev().unwrap();
    assert!(look.is_good() && look.checks.len() == 1 && look.scene == "yard", "{look}");
    assert_eq!(play.host.critic_verb(&json!({"limits": true})).unwrap()["script"], "step 7");
}

/// Nothing says so later: without a palette no color is measured.
#[test]
fn other_colors_need_a_palette_in_each_scene() {
    let mistakes = |limits: &str| told(&yard(SCENE, limits).1.mistakes());
    let palette = "[scenes.yard.palette]\nteal = [0, 1]\n";
    for (limits, place) in [
        ("others = 0.1\n", ":1: "),
        ("others = 0.1\n[scenes.yard]\ncontrast = 0.1\n", ":1: "),
        ("contrast = 0.1\n[scenes.yard]\nothers = 0.1\n", ":3: "),
    ] {
        let told = mistakes(limits);
        assert!(told.contains(place) && told.contains("no palette") && told.lines().count() <= 2, "{limits}{told}");
    }
    assert_eq!(mistakes(&format!("others = 0.1\n{palette}")), "");
    assert_eq!(mistakes("[palette]\nteal = [0, 1]\n[scenes.yard]\nothers = 0.1\n"), "");
}

#[test]
fn the_example_can_be_read() {
    let text: String =
        EXAMPLE.lines().filter_map(|line| line.strip_prefix("    ")).map(|line| format!("{line}\n")).collect();
    let limits = crate::tuning::read::<Limits>(FILE, &text).unwrap();
    assert!(
        limits.palette.keys().all(|name| colors::parse(name).is_some()) && limits.scenes["boss"].brightness.is_some()
    );
}

/// It has another pattern in each tick, and would turn the same game now good and now bad.
#[test]
fn grain_does_not_count() {
    let limits = "brightness = [0, 1]\nclipped_dark = 1\nothers = 1\n[palette]\nteal = [0, 1]\nsand = [0, 1]\n";
    let checks = |grain: &str| {
        let scene = SCENE.replace("ambient = 1", &format!("ambient = 1\nsky.tone = \"agx\"\nsky.grain = {grain}"));
        yard(&scene, limits).1.lookdev().unwrap().checks
    };
    assert_eq!(checks("0"), checks("1"));
}

/// Sprites have no light and no sky. All the rest is measured in them too.
#[test]
fn a_flat_game_has_colors_and_a_player_too() {
    let scene = "[entities.eye]\ncamera2 = { height = 10 }\nat = [0, 0]\n\
                 [entities.ground]\nat = [0, -4]\nshape2 = { form.rect.size = [40, 4], fill = \"#227c7c\" }\n\
                 [entities.player]\nat = [0, -1]\nshape2 = { form.rect.size = [1, 2], fill = \"#d02a2a\", layer = 1 }\n";
    let limits = "contrast = 0.15\nkey_to_fill = [2, 4]\nbrightness = [0.9, 1]\n[palette]\nteal = [0.2, 0.5]\nred = [0.005, 0.05]\n";
    let (_folder, mut play) = yard(scene, limits);
    let look = play.lookdev().unwrap();
    for limit in ["contrast", "palette.teal", "palette.red"] {
        assert!(find(&look, limit).good, "{look}");
    }
    assert!(
        find(&look, "key_to_fill").fix.contains("out") && find(&look, "brightness").fix.contains("flat game"),
        "{look}"
    );
}
