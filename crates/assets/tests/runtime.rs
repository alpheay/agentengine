//! Cooking, loading and reloading with a few small sources.
use agentengine_assets::{
    Assets, Change, Format, Kind, Model, Report, Root, Rules, Sound, Text, Texture, Watcher, cook, write_pack,
};
use agentengine_core::{Reload, Table};
use serde::Deserialize;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

/// Sources in a temporary folder and the place they are cooked to.
struct Studio {
    folder: tempfile::TempDir,
}

impl Studio {
    fn new() -> Self {
        let studio = Self { folder: tempfile::tempdir().unwrap() };
        studio.image("hull.png", [200, 100, 50, 255]);
        studio.image("icons/a.png", [10, 20, 30, 255]);
        studio.image("icons/b.png", [40, 50, 60, 255]);
        studio
    }

    fn sources(&self) -> PathBuf {
        self.folder.path().join("sources")
    }

    fn out(&self) -> PathBuf {
        self.folder.path().join("cooked")
    }

    fn write(&self, name: &str, bytes: impl AsRef<[u8]>) {
        let path = self.sources().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn image(&self, name: &str, colour: [u8; 4]) {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(8, 8, image::Rgba(colour)).write_to(&mut png, image::ImageFormat::Png).unwrap();
        self.write(name, png.into_inner());
    }

    fn roots(&self) -> Vec<Root> {
        vec![Root::new("", self.sources())]
    }

    fn cook(&self) -> Report {
        cook(&self.roots(), &self.out()).unwrap()
    }

    fn assets(&self) -> Assets {
        assert!(self.cook().faults.is_empty());
        Assets::open(self.out()).unwrap()
    }
}

fn colour(texture: &Texture) -> [u8; 4] {
    texture.level(0, 0)[..4].try_into().unwrap()
}

fn texts(report: &Report) -> Vec<String> {
    report.faults.iter().map(ToString::to_string).collect()
}

#[test]
fn only_what_changed_is_cooked() {
    let studio = Studio::new();
    assert_eq!(studio.cook().cooked, ["hull.png", "icons/a.png", "icons/b.png"]);
    let again = studio.cook();
    assert_eq!((again.cooked.len(), again.unchanged), (0, 3));

    studio.image("hull.png", [1, 2, 3, 255]);
    let one = studio.cook();
    assert_eq!((one.cooked, one.unchanged), (vec!["hull.png".into()], 2));

    // Settings are an input too, and only for the files they name.
    studio.write("assets.toml", "[[texture]]\nfiles = [\"icons/a.png\"]\nmipmaps = false\n");
    assert_eq!(studio.cook().cooked, ["icons/a.png"]);

    std::fs::remove_file(studio.sources().join("icons/b.png")).unwrap();
    let fewer = studio.cook();
    assert_eq!((fewer.cooked.len(), fewer.removed), (0, vec!["icons/b.png".to_owned()]));
    // A lost blob is made again.
    std::fs::remove_dir_all(studio.out().join("blobs")).unwrap();
    assert_eq!(studio.cook().cooked.len(), 2);
}

#[test]
fn the_result_does_not_depend_on_the_place_or_the_order() {
    let (one, two) = (Studio::new(), Studio::new());
    one.image("hull.png", [9, 9, 9, 255]);
    one.cook();
    one.image("hull.png", [200, 100, 50, 255]);
    let packed = |studio: &Studio| {
        studio.cook();
        let pack = studio.folder.path().join("game.pack");
        write_pack(&studio.out(), &pack).unwrap();
        std::fs::read(pack).unwrap()
    };
    assert!(packed(&one) == packed(&two));
}

#[test]
fn a_damaged_source_keeps_its_last_good_version() {
    let studio = Studio::new();
    let assets = studio.assets();
    let hull = assets.load::<Texture>("hull.png");
    hull.wait().unwrap();

    studio.write("hull.png", b"not an image");
    let report = studio.cook();
    assert_eq!(report.faults.len(), 1, "{:?}", texts(&report));
    assert!(report.faults[0].file.ends_with("hull.png"));
    assert!(assets.refresh().unwrap().is_empty());
    assert_eq!(colour(&hull.wait().unwrap()), [200, 100, 50, 255]);
    // It is reported until it is repaired.
    assert_eq!(studio.cook().faults.len(), 1);
}

#[test]
fn recipes_name_the_line_of_a_mistake() {
    let studio = Studio::new();
    studio.write("assets.toml", "[[texture]]\nfiles = [\"hull.png\",\n  \"gone/*.png\"]\nmipmaps = false\n");
    let report = studio.cook();
    assert_eq!(report.faults.len(), 1, "{:?}", texts(&report));
    assert_eq!(report.faults[0].line, 3);
    assert!(report.faults[0].file.ends_with("assets.toml"));

    studio.write("assets.toml", "[[texture]]\nfiles = []\nmipmap = false\n");
    let fault = cook(&studio.roots(), &studio.out()).unwrap_err();
    assert_eq!(fault.line, 3, "{fault}");

    studio.write("assets.toml", "");
    studio.write("notes.doc", "hello");
    let report = studio.cook();
    assert!(texts(&report)[0].contains("notes.doc: no asset uses this file"));
}

#[test]
fn sheets_and_layers() {
    let studio = Studio::new();
    studio.write("assets.toml", "[[atlas]]\npath = \"icons.atlas\"\nimages = [\"icons/*.png\"]\n");
    let assets = studio.assets();
    let icons = assets.get::<Texture>("icons.atlas").unwrap();
    assert_eq!(icons.regions.len(), 2);
    assert!(!assets.contains("icons/a.png"));

    studio.write("assets.toml", "[[array]]\npath = \"icons.array\"\nlayers = [\"icons/b.png\", \"icons/a.png\"]\n");
    let icons = studio.assets().get::<Texture>("icons.array").unwrap();
    assert_eq!(icons.layers, 2);
    assert_eq!(icons.level(0, 0)[..4], [40, 50, 60, 255]);
    assert_eq!(icons.level(1, 0)[..4], [10, 20, 30, 255]);
}

#[test]
fn a_folder_brings_its_own_recipe_and_pictures_can_be_compressed() {
    let studio = Studio::new();
    studio.image("walls/oak/color.png", [200, 100, 50, 255]);
    studio.image("walls/oak/normal.png", [128, 128, 255, 255]);
    studio.image("walls/oak/plain.png", [200, 100, 50, 255]);
    studio.write("assets.toml", "[[texture]]\nfiles = [\"walls/*/*.png\"]\nmipmaps = false\ncompress = \"none\"\n");
    let own = "[[texture]]\nfiles = [\"color.png\"]\ncompress = \"color\"\n\
               [[texture]]\nfiles = [\"normal.png\"]\ncompress = \"normal\"\n";
    studio.write("walls/oak/assets.toml", own);
    let sky = image::RgbaImage::from_pixel(1024, 512, image::Rgba([90, 130, 200, 255]));
    let mut png = std::io::Cursor::new(Vec::new());
    sky.write_to(&mut png, image::ImageFormat::Png).unwrap();
    studio.write("skies/day.png", png.into_inner());
    studio.image("skies/small.png", [9, 9, 9, 255]);
    let assets = studio.assets();
    let get = |path: &str| assets.get::<Texture>(path).unwrap();

    let color = get("walls/oak/color.png");
    assert_eq!((color.format, color.levels, color.data().len()), (Format::Bc7, 1, 8 * 8));
    let texel = &color.rgba(0, 0)[..4];
    assert!(texel.iter().zip([200u8, 100, 50, 255]).all(|(a, b)| a.abs_diff(b) <= 1), "{texel:?}");
    assert_eq!(get("walls/oak/normal.png").format, Format::Bc5);
    assert_eq!(get("walls/oak/plain.png").format, Format::Rgba8);
    assert_eq!(get("skies/day.png").format, Format::Bc7);
    assert_eq!(get("skies/small.png").format, Format::Rgba8);

    studio.image("odd.png", [1, 2, 3, 255]);
    studio.write("odd.svg", "<svg xmlns='http://www.w3.org/2000/svg' width='6' height='6'/>");
    studio.write("assets.toml", "[[texture]]\nfiles = [\"odd.*\"]\ncompress = \"color\"\n");
    let faults = texts(&studio.cook());
    assert!(faults.len() == 1 && faults[0].contains("6 x 6 texels cannot be compressed"), "{faults:?}");
}

#[test]
fn loading() {
    let studio = Studio::new();
    let assets = studio.assets();
    // The same asset is loaded once and shared.
    let (a, b) = (assets.load::<Texture>("hull.png"), assets.load::<Texture>("hull.png"));
    assert!(std::sync::Arc::ptr_eq(&a.wait().unwrap(), &b.wait().unwrap()));
    assert!(a.get().is_some() && a.fault().is_none() && a.version() == 1);
    assert_eq!(assets.list(Kind::Texture, "icons/"), ["icons/a.png", "icons/b.png"]);

    let message = |fault: agentengine_core::Fault| fault.to_string();
    assert_eq!(
        message(assets.get::<Texture>("hul.png").unwrap_err()),
        "hul.png: no such asset (fix: did you mean hull.png?)"
    );
    assert!(message(assets.get::<Sound>("hull.png").unwrap_err()).contains("is a Texture, not a Sound"));
    let missing = assets.load::<Model>("ship.gltf");
    assert!(missing.wait().is_err() && missing.get().is_none() && missing.fault().is_some());
}

#[test]
fn a_pack_holds_the_same_assets() {
    let studio = Studio::new();
    let folder = studio.assets();
    let path = studio.folder.path().join("game.pack");
    write_pack(&studio.out(), &path).unwrap();
    let pack = Assets::open(&path).unwrap();
    for name in folder.list(Kind::Texture, "") {
        let (a, b) = (folder.get::<Texture>(&name), pack.get::<Texture>(&name));
        assert_eq!(a.unwrap().data(), b.unwrap().data());
    }

    let whole = std::fs::read(&path).unwrap();
    for damaged in [&whole[..whole.len() - 1], &whole[..40], b"", b"nonsense, but long enough"] {
        std::fs::write(&path, damaged).unwrap();
        let fault = Assets::open(&path).err().unwrap().to_string();
        assert!(fault.contains("damaged asset pack"), "{fault}");
    }
    assert!(Assets::open(studio.folder.path().join("nowhere")).is_err());
}

#[test]
fn a_pack_is_checked_once() {
    let studio = Studio::new();
    studio.assets();
    let (path, memory) = (studio.folder.path().join("game.pack"), studio.folder.path().join("checked"));
    write_pack(&studio.out(), &path).unwrap();
    // The last bytes belong to a compressed image.
    let flip_a_bit = |time: SystemTime| {
        let mut bytes = std::fs::read(&path).unwrap();
        let at = bytes.len() - 20;
        bytes[at] ^= 1;
        std::fs::write(&path, bytes).unwrap();
        File::options().write(true).open(&path).unwrap().set_modified(time).unwrap();
    };
    let time = std::fs::metadata(&path).unwrap().modified().unwrap();
    flip_a_bit(time);
    let fault = Assets::open_pack(&path, &memory).err().unwrap();
    assert_eq!(fault.cause, "damaged asset pack");
    assert!(!memory.exists(), "a damaged pack must not count as checked");
    let checked_on_reading = Assets::open(&path).unwrap();
    assert!(checked_on_reading.list(Kind::Texture, "").iter().any(|p| checked_on_reading.get::<Texture>(p).is_err()));

    flip_a_bit(time);
    let pack = Assets::open_pack(&path, &memory).unwrap();
    assert_eq!(colour(&pack.get::<Texture>("hull.png").unwrap()), [200, 100, 50, 255]);
    // The same file is trusted, one with another date is not.
    flip_a_bit(time);
    assert!(Assets::open_pack(&path, &memory).is_ok());
    let file = File::options().write(true).open(&path).unwrap();
    file.set_modified(time + Duration::from_secs(5)).unwrap();
    assert!(Assets::open_pack(&path, &memory).is_err());
}

const SHIP: &str = r#"{"asset": {"version": "2.0"}, "scenes": [{"nodes": []}], "nodes": [],
"materials": [{"name": "Glass", "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}, "extras": {"shader": "windows"}}],
"textures": [{"source": 0}], "images": [{"uri": "hull.png"}], "buffers": [{"uri": "ship.bin", "byteLength": 0}]}"#;

fn model(studio: &Studio) -> Arc<Model> {
    Assets::open(studio.out()).unwrap().get::<Model>("ship.gltf").unwrap()
}

#[test]
fn a_model_waits_for_its_images() {
    let studio = Studio::new();
    studio.write("ship.gltf", SHIP);
    studio.write("ship.bin", "");
    studio.assets();
    let manifest = std::fs::read_to_string(studio.out().join("manifest.json")).unwrap();
    assert!(
        manifest.contains("\"uses\": [\n        \"hull.png\"\n      ],\n      \"shaders\": [\n        \"windows\""),
        "{manifest}"
    );

    // A new model with an image that does not exist.
    studio.write("ship.gltf", SHIP.replace("hull.png", "gone.png").replace("Glass", "Ice"));
    for _ in 0..2 {
        let report = studio.cook();
        assert!(texts(&report)[0].contains("ship.gltf: uses gone.png, which is not an image"), "{:?}", texts(&report));
        assert_eq!(model(&studio).materials[0].name, "Glass");
    }
    // With an image that exists but is damaged.
    studio.write("gone.png", "damaged");
    assert_eq!(studio.cook().faults.len(), 2);
    assert_eq!(model(&studio).materials[0].name, "Glass");
    // All good at last.
    studio.image("gone.png", [1, 1, 1, 255]);
    assert_eq!((texts(&studio.cook()), model(&studio).materials[0].name.as_str()), (vec![], "Ice"));

    // The image of an unchanged model goes away: both stay until that is settled.
    std::fs::remove_file(studio.sources().join("gone.png")).unwrap();
    for _ in 0..2 {
        let report = studio.cook();
        assert_eq!((report.faults.len(), report.removed.len()), (1, 0));
        let assets = Assets::open(studio.out()).unwrap();
        assert_eq!(colour(&assets.get::<Texture>("gone.png").unwrap()), [1, 1, 1, 255]);
    }
    std::fs::remove_file(studio.sources().join("ship.gltf")).unwrap();
    std::fs::remove_file(studio.sources().join("ship.bin")).unwrap();
    assert_eq!(studio.cook().removed, ["gone.png", "ship.gltf"]);
}

/// A `.glb` file with nothing but a material and the image it uses.
fn robot(colour: [u8; 4]) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(1, 1, image::Rgba(colour));
    wearing(&[("skin", image)], r#""pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}"#)
}

/// A `.glb` file with one material and its images.
fn wearing(images: &[(&str, image::RgbaImage)], material: &str) -> Vec<u8> {
    let (mut data, mut list, mut views, mut textures) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (i, (name, image)) in images.iter().enumerate() {
        let mut png = std::io::Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let png = png.into_inner();
        views.push(format!(r#"{{"buffer": 0, "byteOffset": {}, "byteLength": {}}}"#, data.len(), png.len()));
        list.push(format!(r#"{{"name": "{name}", "bufferView": {i}}}"#));
        textures.push(format!(r#"{{"source": {i}}}"#));
        data.extend(png);
    }
    let mut text = format!(
        r#"{{"nodes": [{{"name": "robot"}}], "materials": [{{{material}}}], "textures": [{}], "images": [{}],
"bufferViews": [{}], "buffers": [{{"byteLength": {}}}]}}"#,
        textures.join(", "),
        list.join(", "),
        views.join(", "),
        data.len()
    );
    text.push_str(&" ".repeat(text.len().next_multiple_of(4) - text.len()));
    data.resize(data.len().next_multiple_of(4), 0);
    let number = |n: usize| (n as u32).to_le_bytes();
    let head = [number(2), number(28 + text.len() + data.len()), number(text.len())];
    [b"glTF", head.as_flattened(), b"JSON", text.as_bytes(), &number(data.len()), b"BIN\0", &data].concat()
}

#[test]
fn large_images_inside_a_model_can_be_kept_in_blocks() {
    let studio = Studio::new();
    let soft = |x: u32, y: u32| image::Rgba([(x / 4) as u8, (y / 4) as u8, 200, 255]);
    let noise = |x: u32, y: u32| {
        let seed = x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663);
        image::Rgba([(seed >> 3) as u8, (seed >> 7) as u8, (seed >> 11) as u8, 255])
    };
    let images = [
        ("color", image::RgbaImage::from_fn(512, 512, soft)),
        (
            "bumps",
            image::RgbaImage::from_fn(512, 512, |x, y| image::Rgba([(x / 8 + 96) as u8, (y / 8 + 96) as u8, 250, 255])),
        ),
        ("small", image::RgbaImage::from_fn(256, 256, soft)),
        ("noise", image::RgbaImage::from_fn(512, 512, noise)),
    ];
    let material = r#""normalTexture": {"index": 1}, "emissiveTexture": {"index": 2}, "occlusionTexture": {"index": 3},
"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}"#;
    studio.write("robot.glb", wearing(&images, material));
    let formats = || {
        assert_eq!(texts(&studio.cook()), Vec::<String>::new());
        let assets = Assets::open(studio.out()).unwrap();
        images.each_ref().map(|(name, _)| assets.get::<Texture>(&format!("robot.glb#{name}")).unwrap().format)
    };
    let plain = Format::Rgba8;
    assert_eq!(formats(), [plain; 4]);
    // Fine noise would suffer, and a small one saves nothing.
    studio.write("assets.toml", "[[model]]\nfiles = [\"**/*.glb\"]\ncompress = true\n");
    assert_eq!(formats(), [Format::Bc7, Format::Bc5, plain, plain]);
    assert!(Rules::read(&studio.sources()).unwrap().compresses("robot.glb"));
    // The same rule is right for a game without such files, and one for a certain file is not.
    std::fs::remove_file(studio.sources().join("robot.glb")).unwrap();
    assert_eq!(texts(&studio.cook()), Vec::<String>::new());
    studio.write("assets.toml", "[[model]]\nfiles = [\"robot.glb\"]\nlods = true\n");
    assert!(texts(&studio.cook())[0].contains("no file matches `robot.glb`"));
    // For other kinds nobody has written such a rule without a file in mind.
    studio.write("assets.toml", "[[texture]]\nfiles = [\"**/*.jpgg\"]\nmipmaps = false\n");
    assert!(texts(&studio.cook())[0].contains("no file matches `**/*.jpgg`"));
}

#[test]
fn images_inside_a_model_live_with_it() {
    let studio = Studio::new();
    let skin = || {
        let assets = Assets::open(studio.out()).unwrap();
        colour(&assets.get::<Texture>("robot.glb#skin").unwrap())
    };
    studio.write("robot.glb", robot([1, 2, 3, 255]));
    assert_eq!(texts(&studio.cook()), Vec::<String>::new());
    assert_eq!(skin(), [1, 2, 3, 255]);
    let again = studio.cook();
    assert_eq!((again.unchanged, again.removed.len(), skin()), (4, 0, [1, 2, 3, 255]));
    // A lost image is made again although the model is still there.
    let manifest = std::fs::read_to_string(studio.out().join("manifest.json")).unwrap();
    let blob = manifest.split("robot.glb#skin").last().unwrap().split("\"blob\": \"").nth(1).unwrap();
    std::fs::remove_file(studio.out().join("blobs").join(blob.split('"').next().unwrap())).unwrap();
    assert_eq!((studio.cook().cooked.len(), skin()), (1, [1, 2, 3, 255]));
    // A damaged file leaves the last good one, image included.
    studio.write("robot.glb", &robot([9, 9, 9, 255])[..200]);
    assert_eq!((studio.cook().faults.len(), skin()), (1, [1, 2, 3, 255]));
    studio.write("robot.glb", robot([9, 9, 9, 255]));
    assert_eq!((studio.cook().faults.len(), skin()), (0, [9, 9, 9, 255]));
    std::fs::remove_file(studio.sources().join("robot.glb")).unwrap();
    assert_eq!(studio.cook().removed, ["robot.glb", "robot.glb#skin"]);
}

#[test]
fn a_model_finds_data_with_another_name() {
    let studio = Studio::new();
    studio
        .write("a/box.gltf", r#"{"nodes": [{"name": "box"}], "buffers": [{"uri": "data%200.bin", "byteLength": 2}]}"#);
    assert!(texts(&studio.cook())[0].contains("its data a/data 0.bin is not there"));
    studio.write("a/data 0.bin", "ab");
    assert_eq!(texts(&studio.cook()), Vec::<String>::new());
    studio.write("a/data 0.bin", "a");
    assert!(texts(&studio.cook())[0].contains("data 0.bin has 1 bytes instead of 2"));
}

#[test]
fn layers_never_move_up() {
    let studio = Studio::new();
    studio.write("assets.toml", "[[array]]\npath = \"icons.array\"\nlayers = [\"icons/a.png\", \"icons/b.png\"]\n");
    studio.assets();
    let second = || {
        let assets = Assets::open(studio.out()).unwrap();
        let array = assets.get::<Texture>("icons.array").unwrap();
        (array.layers, array.level(1, 0)[0])
    };
    let whole = std::fs::read(studio.sources().join("icons/a.png")).unwrap();
    std::fs::remove_file(studio.sources().join("icons/a.png")).unwrap();
    let report = studio.cook();
    assert!(texts(&report)[0].contains("assets.toml:3: no file matches `icons/a.png`"), "{:?}", texts(&report));
    assert_eq!(second(), (2, 40));
    studio.write("icons/a.png", &whole[..whole.len() / 2]);
    assert_eq!((studio.cook().faults.len(), second()), (1, (2, 40)));
    studio.write("icons/a.png", whole);
    assert_eq!((texts(&studio.cook()), second()), (vec![], (2, 40)));
}

/// Run `work` on several threads at once.
fn together<T: Send>(threads: usize, work: impl Fn() -> T + Sync) -> Vec<T> {
    std::thread::scope(|scope| {
        let running: Vec<_> = (0..threads).map(|_| scope.spawn(&work)).collect();
        running.into_iter().map(|thread| thread.join().unwrap()).collect()
    })
}

#[test]
fn many_writers_do_not_disturb_each_other() {
    let studio = Studio::new();
    // All of them become the same blob.
    (0..80).for_each(|i| studio.image(&format!("twins/{i}.png"), [7, 7, 7, 255]));
    let reports = together(5, || studio.cook());
    assert!(reports.iter().all(|report| report.faults.is_empty() && report.cooked.len() + report.unchanged == 83));
    assert_eq!(reports.iter().map(|report| report.cooked.len()).sum::<usize>(), 83, "the others wait and find it done");
    let assets = Assets::open(studio.out()).unwrap();
    assert_eq!(assets.list(Kind::Texture, "twins/").len(), 80);

    let pack = studio.folder.path().join("game.pack");
    together(5, || write_pack(&studio.out(), &pack)).into_iter().for_each(|result| result.unwrap());
    assert_eq!(Assets::open(&pack).unwrap().list(Kind::Texture, "").len(), 83);
    let left: Vec<_> = std::fs::read_dir(studio.folder.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left.len(), 3, "sources, cooked and the pack: {left:?}");
}

#[test]
fn an_interrupted_cook_is_noticed() {
    let studio = Studio::new();
    studio.assets();
    let (state, source) = (studio.out().join("state.json"), studio.sources().join("hull.png"));
    let first = (std::fs::read(&state).unwrap(), std::fs::read(&source).unwrap());
    let time = std::fs::metadata(&source).unwrap().modified().unwrap();
    studio.image("hull.png", [1, 2, 3, 255]);
    studio.cook();
    // The manifest was written, the state was not, and the image is undone.
    std::fs::write(&state, first.0).unwrap();
    std::fs::write(&source, first.1).unwrap();
    File::options().write(true).open(&source).unwrap().set_modified(time).unwrap();
    assert_eq!(studio.cook().cooked, ["hull.png"]);
    assert_eq!(colour(&studio.assets().get::<Texture>("hull.png").unwrap()), [200, 100, 50, 255]);
}

#[test]
fn damaged_blobs_are_noticed_and_repaired() {
    let studio = Studio::new();
    studio.assets();
    for entry in std::fs::read_dir(studio.out().join("blobs")).unwrap() {
        let path = entry.unwrap().path();
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[16] ^= 1;
        std::fs::write(path, bytes).unwrap();
    }
    let assets = Assets::open(studio.out()).unwrap();
    let fault = assets.get::<Texture>("hull.png").unwrap_err();
    assert_eq!((fault.cause.as_str(), fault.fix.as_str()), ("damaged cooked file", "cook the assets again"));
    assert_eq!(studio.cook().cooked.len(), 3);
    assert_eq!(colour(&assets.get::<Texture>("hull.png").unwrap()), [200, 100, 50, 255]);
}

#[test]
fn cleaning_up_touches_only_what_a_cook_made() {
    let studio = Studio::new();
    studio.assets();
    let old = SystemTime::now() - Duration::from_secs(7200);
    let put = |name: &str| {
        let path = studio.out().join(name);
        std::fs::write(&path, "x").unwrap();
        File::options().write(true).open(&path).unwrap().set_modified(old).unwrap();
        path
    };
    let blob = "0123456789abcdef0123456789abcdef";
    let ours = [format!("blobs/{blob}"), format!("blobs/{blob}.12-3.part"), "manifest.json.12-3.part".into()];
    let ours = ours.map(|name| put(&name));
    let others = ["blobs/notes.doc", "blobs/mine.part", "blobs/0123", "notes.12-3.part"].map(put);
    let used: Vec<PathBuf> =
        std::fs::read_dir(studio.out().join("blobs")).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(used.len(), 3 + 2 + 3);
    studio.cook();
    assert!(ours.iter().all(|path| !path.exists()));
    assert!(others.iter().all(|path| path.exists()));
    assert_eq!(std::fs::read_dir(studio.out().join("blobs")).unwrap().count(), 3 + 3);
}

#[test]
fn a_value_in_use_is_shared() {
    let studio = Studio::new();
    studio.image("copy.png", [200, 100, 50, 255]);
    let assets = studio.assets();
    let first = assets.get::<Texture>("hull.png").unwrap();
    assert!(Arc::ptr_eq(&first, &assets.get::<Texture>("hull.png").unwrap()));
    assert!(Arc::ptr_eq(&first, &assets.load::<Texture>("hull.png").wait().unwrap()));
    assert!(Arc::ptr_eq(&first, &assets.get::<Texture>("copy.png").unwrap()), "the same content");
    let memory = Arc::downgrade(&first);
    drop(first);
    // The job of `load` may just be finding out that there is nothing to do.
    let began = Instant::now();
    while memory.upgrade().is_some() {
        assert!(began.elapsed() < Duration::from_secs(10), "nobody keeps it in secret");
        std::thread::yield_now();
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Parts {
    count: u32,
    mass: f64,
}

static PARTS: Table<Parts> = Table::new("data/parts.toml", "count = 3\nmass = 1.0\n").checked(|parts, problems| {
    problems.range("count", parts.count.into(), 1.0..=9.0);
    problems.range("mass", parts.mass, 0.5..=2.0);
});

/// The next news of a watcher, sorted by path.
fn next(watcher: &Watcher) -> Vec<Change> {
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(20) {
        let mut changes = watcher.poll();
        if !changes.is_empty() {
            // The rest of one update is sent within the same moment.
            std::thread::sleep(Duration::from_millis(20));
            changes.extend(watcher.poll());
            changes.sort_by(|a, b| a.path.cmp(&b.path));
            return changes;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("no change arrived");
}

fn good(path: &str) -> Change {
    Change { path: path.into(), faults: Vec::new() }
}

fn watch(studio: &Studio, assets: &Assets, tables: Vec<&'static dyn Reload>) -> Watcher {
    Watcher::start(assets.clone(), studio.roots(), studio.out(), studio.folder.path(), tables).unwrap()
}

#[test]
fn images_change_while_the_game_runs() {
    let studio = Studio::new();
    let assets = studio.assets();
    let hull = assets.load::<Texture>("hull.png");
    hull.wait().unwrap();
    let watcher = watch(&studio, &assets, vec![]);

    studio.image("hull.png", [1, 2, 3, 255]);
    assert_eq!(next(&watcher), [good("hull.png")]);
    assert_eq!((colour(&hull.get().unwrap()), hull.version()), ([1, 2, 3, 255], 2));

    // An image that is gone for a while keeps its last version, and the news
    // says when it is back.
    let path = studio.sources().join("hull.png");
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let changes = next(&watcher);
    assert_eq!((changes[0].path.as_str(), changes[0].faults[0].cause.as_str()), ("hull.png", "no such asset"));
    assert!(hull.fault().is_some() && hull.get().is_some());
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(next(&watcher), [good("hull.png")]);
    assert!(hull.fault().is_none());
    assert_eq!(hull.version(), 2, "nothing to upload again");

    // A damaged one is a problem of the source, which has its end too.
    studio.write("hull.png", "damaged");
    let changes = next(&watcher);
    assert_eq!((changes.len(), changes[0].path.as_str(), changes[0].faults.len()), (1, "", 1));
    studio.image("hull.png", [1, 2, 3, 255]);
    assert_eq!(next(&watcher), [good("")]);
}

#[test]
fn tables_change_while_the_game_runs() {
    let studio = Studio::new();
    let file: &Path = &studio.folder.path().join(PARTS.path());
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, "count = 3\nmass = 1.0\n").unwrap();
    let assets = studio.assets();
    let watcher = watch(&studio, &assets, vec![&PARTS]);

    std::fs::write(file, "# More\ncount = 5\nmass = 1.5\n").unwrap();
    assert_eq!(next(&watcher), [good("data/parts.toml")]);
    assert_eq!((PARTS.get().count, PARTS.get().mass), (5, 1.5));

    // Every problem at once, and the old table stays.
    std::fs::write(file, "count = 20\n\nmass = 0\n").unwrap();
    let faults: Vec<String> = next(&watcher)[0].faults.iter().map(ToString::to_string).collect();
    assert_eq!(faults[0], "data/parts.toml:1: 20 is out of range (fix: use 1 to 9)");
    assert_eq!(faults[1], "data/parts.toml:3: 0 is out of range (fix: use 0.5 to 2)");
    assert_eq!(PARTS.get().count, 5);

    // The text that is in use comes back.
    std::fs::write(file, "# More\ncount = 5\nmass = 1.5\n").unwrap();
    assert_eq!(next(&watcher), [good("data/parts.toml")]);
}

#[test]
fn texts_are_in_the_pack() {
    let studio = Studio::new();
    studio.write("scenes/level.toml", "[entities.one]\n");
    let assets = studio.assets();
    assert_eq!(assets.list(Kind::Text, ""), ["scenes/level.toml"]);
    let pack = studio.out().join("game.pack");
    agentengine_assets::write_pack(&studio.out(), &pack).unwrap();
    let text = Assets::open(&pack).unwrap().get::<Text>("scenes/level.toml").unwrap();
    assert_eq!(text.0, "[entities.one]\n");
}
