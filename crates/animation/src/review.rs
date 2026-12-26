//! What to know about a model before it is in a game: how large it is, how it stands, what it costs, and what is
//! probably wrong with it. For whoever just got a file and has not seen it.
use crate::describe::{limits, points};
use crate::rig::Rig;
use agentengine_assets::{Alpha, Format, Model, Surface, Texture};
use agentengine_core::{Fault, Vec2, Vec3};
use std::collections::{BTreeMap, BTreeSet};

/// A picture of a model, as it lies on the graphics card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
    /// It is in blocks, which take a quarter.
    pub blocks: bool,
    /// A rule asks for blocks. If it has none in spite of that, its sides do not allow them, or they would harm it.
    pub asked: bool,
}

impl From<&Texture> for Picture {
    fn from(texture: &Texture) -> Self {
        let blocks = texture.format != Format::Rgba8;
        Self { width: texture.width, height: texture.height, bytes: texture.data().len(), blocks, asked: false }
    }
}

/// What a scene or a graph can do about a finding, while the file stays as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remedy {
    /// Show it larger or smaller.
    Scale,
    /// Turn it upright.
    Turn,
    /// Make it the child of something, with an offset.
    Parent,
    /// Show one of its parts at a time.
    Part,
}

/// Something that is probably wrong.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub cause: String,
    pub fix: String,
    /// There is hardly a model that is meant so. The others are for whoever asks.
    pub sure: bool,
    pub remedy: Option<Remedy>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Review {
    pub facts: Vec<String>,
    /// The worst first.
    pub findings: Vec<Finding>,
}

/// Lines of a whole review.
const LINES: usize = 15;
const TIDY: &str = "`tidy` is `cargo run --release -p agentengine-animation --example tidy -- FILE --out NEW.glb` in the folder of the engine";
/// More triangles than this are many for a model without coarser levels.
const HEAVY: u32 = 10_000;
/// More triangles than this are felt when they are something that others walk on or run into: about a millisecond for
/// each thousand and each copy.
const SOLID: usize = 20_000;
/// More draws than this are many for one thing.
const DRAWS: usize = 16;
/// More bytes of pictures than this are many for one model.
const PICTURES: usize = 64 << 20;
/// Texels that a picture needs for each metre of its model, so that they are not seen from half a metre away.
const DENSE: f64 = 2048.;

/// Look a model over. `file` is its path below `assets`, for the lines that go into a file, and `pictures` has what
/// is there of the paths in [`Model::images`].
pub fn review(file: &str, model: &Model, pictures: &BTreeMap<String, Picture>) -> Review {
    let rig = Rig::of(model);
    let points = points(model, &rig.show(&rig.skeleton.rest));
    let mut review = Review::default();
    if points.is_empty() {
        let bones = if rig.clips.is_empty() { String::new() } else { format!(", but {} clips", rig.clips.len()) };
        review.facts.push(format!("it has no mesh{bones}"));
        return review;
    }
    let (low, high) = limits(&points);
    review.size(low, high, !model.skins.is_empty());
    review.stand(low, high, &rig);
    review.triangles(model);
    let all = surfaces(model).map(|surface| surface.indices as usize / 3).sum();
    if let Some((cause, fix)) = solid(all, low, high).filter(|_| model.skins.is_empty()) {
        review.find(false, cause, fix);
    }
    review.draws(model);
    review.surfaces(model);
    review.pictures(file, model, pictures, high - low);
    if !model.notes.is_empty() {
        let first = model.notes.iter().take(2).map(String::as_str).collect::<Vec<_>>().join("; ");
        let more = model.notes.len().saturating_sub(2);
        let more = if more > 0 { format!("; and {more} more, which `describe` lists") } else { String::new() };
        review.facts.push(format!("to know: {first}{more}"));
    }
    review.findings.sort_by_key(|finding| !finding.sure);
    review
}

/// What so many triangles cost whoever makes them `solid`, and what to write instead. `None` if nobody feels it.
pub fn solid(triangles: usize, low: Vec3, high: Vec3) -> Option<(String, String)> {
    let numbers = |v: Vec3| format!("[{:.2}, {:.2}, {:.2}]", v.x, v.y, v.z);
    let (size, middle) = (numbers(high - low), numbers((low + high) * 0.5));
    (triangles > SOLID).then(|| {
        let cause = format!(
            "with `solid` all of its {triangles} triangles can be hit, and each copy costs about {} ms at the start",
            triangles / 1000
        );
        let fix =
            format!("write a simple shape in its place: `collider = {{ shape.box.size = {size}, offset = {middle} }}`");
        (cause, fix)
    })
}

impl Review {
    /// All of it, in at most 14 lines, as the name of the file comes first.
    pub fn text(&self) -> String {
        let mut lines = self.facts.clone();
        let room = LINES.saturating_sub(lines.len() + 2);
        let shown = if self.findings.len() > room { room.saturating_sub(1) } else { room };
        let one = |finding: &Finding| format!("- {} (fix: {})", finding.cause, finding.fix);
        lines.extend(self.findings.iter().take(shown).map(one));
        if self.findings.len() > shown {
            lines.push(format!("- and {} smaller things", self.findings.len() - shown));
        } else if self.findings.is_empty() {
            lines.push("nothing looks wrong".into());
        }
        if self.findings.iter().take(shown).any(|finding| finding.fix.contains("`tidy")) {
            lines.push(TIDY.into());
        }
        lines.join("\n")
    }

    /// What nobody can have meant, in one line for the list of all models. `is_open` says whether the game shows the
    /// model somewhere without this remedy.
    pub fn warning(&self, file: &str, is_open: impl Fn(Remedy) -> bool) -> Option<Fault> {
        let counts = |finding: &&Finding| finding.sure && finding.remedy.is_none_or(&is_open);
        let sure: Vec<&Finding> = self.findings.iter().filter(counts).collect();
        let first = sure.first()?;
        let more = match sure.len() {
            1 => String::new(),
            count => format!(", and {} more: `agentengine check --model {file}`", count - 1),
        };
        Some(Fault::new(format!("{}{more}", first.cause)).at(format!("assets/{file}"), 0).fix(first.fix.clone()))
    }

    fn find(&mut self, sure: bool, cause: impl Into<String>, fix: impl Into<String>) -> &mut Finding {
        self.findings.push_mut(Finding { cause: cause.into(), fix: fix.into(), sure, remedy: None })
    }

    fn size(&mut self, low: Vec3, high: Vec3, is_body: bool) {
        let size = high - low;
        self.facts.push(format!("size: {} wide, {} high, {} deep", metres(size.x), metres(size.y), metres(size.z)));
        let largest = largest(size);
        // A figure is as large as somebody, and other things can be a mountain or a coin.
        let [least, most, never] = if is_body { [0.05, 20., 100.] } else { [0.005, 100., 2000.] };
        let (why, scale) = match largest {
            n if n < least => {
                ("it was probably made smaller when it was exported", if is_body { "100" } else { "1000" })
            }
            n if n <= most => return,
            n if n > 1000. => ("its numbers are probably millimetres", "0.001"),
            _ => ("its numbers are probably centimetres", "0.01"),
        };
        let fix = if is_body {
            format!("write `scale = {scale}` below [figure] in its graph, or give `tidy` its `--height`")
        } else {
            format!(
                "write `transform.scale = [{scale}, {scale}, {scale}]` where a scene shows it, or export it in metres"
            )
        };
        let sure = largest > never || largest < least;
        self.find(sure, format!("it is {} large: {why}", metres(largest)), fix).remedy = Some(Remedy::Scale);
    }

    fn stand(&mut self, low: Vec3, high: Vec3, rig: &Rig) {
        let (size, middle) = (high - low, (low + high) * 0.5);
        let largest = largest(size);
        let near = |a: f32, b: f32, by: f64| f64::from((a - b).abs()) < by * largest;
        let inside = |at: f32, low: f32, high: f32| (low..=high).contains(&at);
        // Which way the top of a leg is from its foot.
        let up = rig.feet.and_then(|[foot, _]| {
            let place = |bone: usize| rig.skeleton.rest.position(&rig.skeleton, bone);
            let above = |bone: usize| rig.skeleton.bones[bone].parent;
            Some(place(above(above(foot.ankle)?)?) - place(foot.ankle))
        });
        // The legs of a crab lie too, but to its sides.
        let lies = up.filter(|up| up.z.abs() > 2. * up.y.abs().max(up.x.abs()));
        let front = rig.skeleton.facing().filter(|_| lies.is_none());
        let looks = match front {
            Some(front) if front.z.abs() < front.x.abs() => "looks to the side",
            Some(front) if front.z > 0. => "looks to +Z",
            Some(_) => "looks to -Z, which is forward",
            None if lies.is_some() => "lies",
            None => {
                "has its front at +Z if it follows glTF, and forward is -Z here: `transform.rotation = [0, 180, 0]`"
            }
        };
        let on_ground = near(low.y, 0., 0.03) && inside(0., low.x, high.x) && inside(0., low.z, high.z);
        let around = [near(middle.x, 0., 0.1), near(middle.y, 0., 0.1), near(middle.z, 0., 0.1)];
        let is_long = f64::from(size.x.max(size.y)) < 0.25 * f64::from(size.z);
        let gap = Vec3::new(outside(low.x, high.x), outside(low.y, high.y), outside(low.z, high.z));
        let far = gap.length();
        let origin = if on_ground {
            "its origin is on the ground below it".to_owned()
        } else if around == [true; 3] {
            format!("its origin is in its middle, so `at = [x, {}, z]` puts it on the ground", short(-low.y))
        } else if far > 0.5 * largest {
            format!("its origin is {} away from it", metres(far))
        } else {
            format!("its origin is {} above its lowest point", metres(f64::from(-low.y)))
        };
        self.facts.push(format!("it {looks}; {origin}"));
        if let Some(up) = lies {
            let turn = if up.z > 0. { "[-90, 0, 0]" } else { "[90, 0, 0]" };
            let fix = format!("export it with +Y up, or write `transform.rotation = {turn}` for a thing that shows it");
            self.find(true, "it lies on its back or its face", fix).remedy = Some(Remedy::Turn);
        } else if front.is_some_and(|front| front.z > 0.5) {
            self.find(
                false,
                "it looks to +Z, and forward is -Z",
                "write `turn = 180` below [figure] in its graph, or let `tidy` turn it",
            );
        } else if up.is_none()
            && near(low.z, 0., 0.01)
            && near(middle.y, 0., 0.05)
            && !around[2]
            && !on_ground
            && !is_long
        {
            let fix = "look at it; `transform.rotation = [-90, 0, 0]` puts it on its feet, or export it with +Y up";
            self.find(false, "it may lie on its back: it stands on z = 0, as in tools where Z is up", fix);
        }
        // Parts of something, such as the stone of a ring, are a little away from it.
        if far > 2. * largest && far > 1. {
            let [x, y, z] = [-middle.x, -low.y, -middle.z].map(short);
            let fix = format!(
                "make it the child of an entity, with `at = [{x}, {y}, {z}]`, or give `tidy` the option `--center true`"
            );
            let cause = "it turns around a point that is far away from it";
            self.find(far > 10. * largest, cause, fix).remedy = Some(Remedy::Parent);
        }
    }

    fn triangles(&mut self, model: &Model) {
        let all: u32 = surfaces(model).map(|surface| surface.indices / 3).sum();
        let levels = surfaces(model).map(|surface| surface.lods.len()).max().unwrap_or(0);
        let of = |level: usize| -> u32 {
            let one = |surface: &Surface| {
                surface.lods.get(level).or(surface.lods.last()).map_or(surface.indices, |lod| lod.indices)
            };
            surfaces(model).map(|surface| one(surface) / 3).sum()
        };
        let further: Vec<String> = (0..levels).map(|level| of(level).to_string()).collect();
        let end =
            if further.is_empty() { String::new() } else { format!(", and {} from further away", further.join(", ")) };
        self.facts.push(format!("triangles: {all}{end}"));
        if all < HEAVY || of(levels.max(1) - 1) * 2 < all {
            return;
        }
        let split =
            surfaces(model).filter(|surface| is_flat(model, surface)).map(|surface| surface.indices / 3).sum::<u32>();
        let cause = format!("{all} triangles are drawn however far away it is");
        if split * 2 > all {
            self.find(
                all >= 5 * HEAVY,
                cause + ", since each face has corners of its own",
                "shade it smooth in the tool that made it, and export it with normals",
            );
        } else {
            self.find(all >= 5 * HEAVY, cause, "make it with fewer, or split what is made of loose pieces");
        }
    }

    fn draws(&mut self, model: &Model) {
        let count = |mesh: u32| model.meshes[mesh as usize].surfaces.len();
        let shown = model.nodes.iter().filter(|node| node.visible).filter_map(|node| node.mesh);
        // The surfaces of a figure with the same material are joined.
        let used: BTreeSet<Option<u32>> = surfaces(model).map(|surface| surface.material).collect();
        let (surfaces, materials) = (shown.map(count).sum::<usize>(), used.len());
        let draws = if model.skins.is_empty() { surfaces } else { materials };
        let clear = model.finishes.iter().filter(|finish| finish.alpha == Alpha::Blend).count();
        let clear = if clear > 0 { format!(", {clear} of them see-through") } else { String::new() };
        self.facts.push(format!(
            "draws: {draws} for each copy, of {} with {}{clear}",
            many(surfaces, "surface"),
            many(materials, "material")
        ));
        if draws <= DRAWS {
            return;
        }
        let sure = draws > 4 * DRAWS;
        if draws > 2 * materials {
            self.find(
                sure,
                format!("{draws} draws for one thing, although it has only {}", many(materials, "material")),
                "`tidy` joins what has the same material and moves together; parts that are shown one by one stay as they are",
            )
            .remedy = Some(Remedy::Part);
        } else {
            self.find(
                sure,
                format!("{draws} draws for one thing, one for each of its {materials} materials"),
                "paint them into one picture in the tool that made it, and keep what shines or is see-through",
            )
            .remedy = Some(Remedy::Part);
        }
    }

    fn surfaces(&mut self, model: &Model) {
        let flat = surfaces(model).filter(|surface| surface.indices >= 3 * 500 && is_flat(model, surface));
        let flat: u32 = flat.map(|surface| surface.indices / 3).sum();
        if flat > 0 && flat < HEAVY {
            self.find(
                false,
                format!("{flat} of its faces are flat, as in a file without normals"),
                "if it should be round: shade it smooth in the tool that made it, and export it with normals",
            );
        }
        let bare = surfaces(model).filter(|surface| {
            let uvs = model.uvs(surface);
            has_picture(model, surface) && uvs.iter().all(|uv| *uv == Vec2::ZERO)
        });
        let names: BTreeSet<&str> =
            bare.filter_map(|surface| Some(&*model.materials[surface.material? as usize].name)).collect();
        if !names.is_empty() {
            let names = names.into_iter().collect::<Vec<_>>().join(", ");
            self.find(
                true,
                format!("it has a picture and no texture coordinates, so one texel is everywhere: material {names}"),
                "unwrap it in the tool that made it, and export it with UVs",
            );
        }
    }

    fn pictures(&mut self, file: &str, model: &Model, pictures: &BTreeMap<String, Picture>, size: Vec3) {
        let paths = model.images();
        if paths.is_empty() {
            return;
        }
        let found: BTreeMap<&str, Picture> =
            paths.iter().filter_map(|path| Some((*path, *pictures.get(*path)?))).collect();
        let bytes: usize = found.values().map(|picture| picture.bytes).sum();
        let mut largest_first: Vec<(&str, Picture)> = found.iter().map(|(path, picture)| (*path, *picture)).collect();
        largest_first.sort_by_key(|(_, picture)| std::cmp::Reverse(picture.bytes));
        let one = |(path, picture): &(&str, Picture)| {
            let blocks = if picture.blocks { " in blocks" } else { "" };
            format!("{} {} x {}{blocks}", last(path), picture.width, picture.height)
        };
        let list = largest_first.iter().take(3).map(one).collect::<Vec<_>>().join(", ");
        let more = if found.len() > 3 { ", .." } else { "" };
        self.facts.push(format!("pictures: {}, {} on the graphics card: {list}{more}", found.len(), megabytes(bytes)));
        for path in paths.iter().filter(|path| !found.contains_key(**path)) {
            self.find(
                true,
                format!("its picture {path} is not there"),
                "put it beside the model, or export a .glb file with everything inside",
            );
        }

        let enough = (DENSE * largest(size).clamp(0.25, 4.)) as u32;
        let wasted = largest_first.iter().filter(|(_, picture)| picture.width.max(picture.height) > 2 * enough);
        let wasted: Vec<_> = wasted.collect();
        if let Some((path, picture)) = wasted.first() {
            let others = if wasted.len() > 1 { format!(" and {} more", wasted.len() - 1) } else { String::new() };
            let side = picture.width.max(picture.height);
            let cause = format!("{}{others} with {side} texels, for a thing of {}", last(path), metres(largest(size)));
            let fix = format!("`tidy --texture {}`, or scale it in a paint program", enough.next_power_of_two());
            self.find(side >= 8 * enough && bytes > PICTURES, cause, fix);
        }
        let plain = largest_first.iter().filter(|(_, picture)| !picture.blocks && picture.bytes > 1 << 20);
        let has_sides = |p: &Picture| p.width.is_multiple_of(4) && p.height.is_multiple_of(4);
        let (noisy, plain): (Vec<_>, Vec<_>) = plain.partition(|(_, picture)| picture.asked && has_sides(picture));
        if let Some((path, picture)) = noisy.first()
            && noisy.iter().map(|(_, picture)| picture.bytes).sum::<usize>() > 16 << 20
        {
            let others = if noisy.len() > 1 { format!(" and {} more", noisy.len() - 1) } else { String::new() };
            let cause = format!("{}{others} stay as they are: blocks would harm such fine noise", last(path));
            self.find(false, cause, format!("`tidy --texture {}`", picture.width.max(picture.height) / 2));
        }
        let saved: usize = plain.iter().map(|(_, picture)| picture.bytes / 4 * 3).sum();
        if saved > 12 << 20 {
            let odd = plain.iter().find(|(_, picture)| !has_sides(picture));
            let cause = format!("its pictures take {}, and a quarter of that in blocks", megabytes(bytes));
            let fix = if let Some((path, picture)) = odd {
                format!("give {} sides that 4 divides, not {} x {}", last(path), picture.width, picture.height)
            } else if plain.iter().any(|(path, _)| path.contains('#')) {
                format!("write `[[model]]` with `files = [\"{file}\"]` and `compress = true` into assets/assets.toml")
            } else {
                "write `[[texture]]` with their `files` and `compress = \"color\"` into assets/assets.toml, `\"normal\"` for bumps".into()
            };
            self.find(bytes > PICTURES, cause, fix);
        }
    }
}

fn surfaces(model: &Model) -> impl Iterator<Item = &Surface> {
    model.meshes.iter().flat_map(|mesh| &mesh.surfaces)
}

/// Whether each face has its own corners, all with the same normal. So does a file without normals look here.
fn is_flat(model: &Model, surface: &Surface) -> bool {
    if surface.vertices != surface.indices || surface.indices < 3 {
        return false;
    }
    let normals = model.directions(surface);
    let corners = model.corners(surface.first_index, surface.indices);
    corners.as_chunks::<3>().0.iter().all(|[a, b, c]| {
        let [a, b, c] = [a, b, c].map(|i| normals[*i as usize]);
        a == b && b == c
    })
}

fn has_picture(model: &Model, surface: &Surface) -> bool {
    let Some(index) = surface.material.map(|index| index as usize) else { return false };
    let more = model.finishes.get(index).is_some_and(|f| f.metallic_roughness_image.is_some());
    more || model.materials[index].image.is_some() || model.materials[index].normal_map.is_some()
}

/// How far 0 is outside of a range, with its sign.
fn outside(low: f32, high: f32) -> f32 {
    low.max(0.) + high.min(0.)
}

fn many(count: usize, what: &str) -> String {
    format!("{count} {what}{}", if count == 1 { "" } else { "s" })
}

fn largest(size: Vec3) -> f64 {
    size.x.max(size.y).max(size.z).into()
}

/// The file without its folder, or the name of a picture inside a model.
fn last(path: &str) -> &str {
    path.rsplit(['/', '#']).next().unwrap_or(path)
}

/// Three digits are enough.
fn metres(length: impl Into<f64>) -> String {
    match length.into() {
        n if n.abs() >= 100. => format!("{n:.0} m"),
        n if n.abs() >= 10. => format!("{n:.1} m"),
        n if n.abs() >= 0.1 || n == 0. => format!("{n:.2} m"),
        n if n.abs() >= 0.01 => format!("{:.1} cm", n * 100.),
        n => format!("{:.2} mm", n * 1000.),
    }
}

fn short(n: f32) -> String {
    let text = format!("{n:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

fn megabytes(bytes: usize) -> String {
    format!("{:.1} MB", bytes as f64 / (1 << 20) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_core::{Quat, Transform3D};

    /// The mannequin, moved as a whole.
    fn moved(by: Transform3D) -> Model {
        let mut model = crate::mannequin().clone();
        for node in model.nodes.iter_mut().filter(|node| node.parent.is_none()) {
            node.transform = by * node.transform;
        }
        model
    }

    #[test]
    fn a_body_that_is_wrong_is_told_with_a_remedy() {
        let look = |by: Transform3D| review("hero.glb", &moved(by), &BTreeMap::new());
        let good = look(Transform3D::IDENTITY);
        assert!(good.facts[0].contains("1.80 m high"), "{:?}", good.facts);
        assert!(good.facts[1].contains("looks to -Z") && good.facts[1].contains("on the ground"), "{:?}", good.facts);
        assert!(good.warning("hero.glb", |_| true).is_none(), "{:?}", good.findings);

        let turned = |axis, angle: f64| Transform3D {
            basis: Quat::from_axis_angle(axis, angle).into(),
            ..Transform3D::IDENTITY
        };
        let half = std::f64::consts::PI;
        let cases = [
            (Transform3D::IDENTITY.scaled(Vec3::splat(100.)), "centimetres", "scale = 0.01", true),
            (Transform3D::IDENTITY.scaled(Vec3::splat(0.01)), "made smaller", "scale = 100", true),
            (turned(Vec3::RIGHT, half / 2.), "lies on its back", "[-90, 0, 0]", true),
            (turned(Vec3::RIGHT, -half / 2.), "lies on its back", "[90, 0, 0]", true),
            (turned(Vec3::UP, half), "looks to +Z", "turn = 180", false),
            (Transform3D::IDENTITY.translated(Vec3::new(40., 0., 3.)), "far away", "[-40, 0, -", true),
        ];
        for (by, cause, fix, sure) in cases {
            let found = look(by);
            let all = &found.findings;
            let fits = |f: &&Finding| f.cause.contains(cause) && f.fix.contains(fix) && f.sure == sure;
            assert!(all.iter().any(|finding| fits(&finding)), "{cause}: {all:?}");
            assert_eq!(found.warning("hero.glb", |_| true).is_some(), sure, "{cause}");
            assert_eq!(found.warning("hero.glb", |_| false), None, "{cause}");
            assert!(found.text().lines().count() <= LINES);
        }
    }

    #[test]
    fn costs_are_told() {
        let mut model = crate::mannequin().clone();
        // Without a skin every surface is a draw. Its pictures are much too large, and one is not there.
        model.skins.clear();
        let surface = model.meshes[0].surfaces[0].clone();
        model.meshes[0].surfaces.extend(vec![surface; 40]);
        model.materials[0].image = Some("mug.glb#wood".into());
        model.materials[0].normal_map = Some(("gone.png".into(), 1.));
        let picture = Picture { width: 8192, height: 8192, bytes: 8192 * 8192 * 16 / 3, blocks: false, asked: false };
        let found = review("mug.glb", &model, &[("mug.glb#wood".to_owned(), picture)].into());
        let text = found.text();
        let expected = ["draws: 43", "43 draws for one thing", "gone.png is not there", "8192 texels, for a thing"];
        assert!(expected.iter().all(|part| text.contains(part)), "{text}");
        assert!(text.contains("`files = [\"mug.glb\"]` and `compress = true`"), "{text}");
        // A figure has a body of its own, and a cup is felt when it is `solid`.
        let solid = |finding: &Finding| finding.cause.starts_with("with `solid` all of its");
        let shape = |finding: &Finding| finding.fix.contains("shape.box.size = [1.") && finding.fix.contains("offset");
        assert!(found.findings.iter().any(|finding| solid(finding) && shape(finding)), "{:?}", found.findings);
        assert!(!review("hero.glb", crate::mannequin(), &BTreeMap::new()).findings.iter().any(solid));
        assert!(text.lines().count() <= LINES, "{text}");
        let warning = found.warning("mug.glb", |_| true).unwrap();
        assert!(warning.cause.contains("more: `agentengine check --model mug.glb`"));
        // The rule is there already, and has done nothing.
        let noisy = Picture { width: 4096, height: 4096, bytes: 4096 * 4096 * 16 / 3, blocks: false, asked: true };
        let text = review("mug.glb", &model, &[("mug.glb#wood".to_owned(), noisy)].into()).text();
        assert!(!text.contains("assets.toml") && text.contains("wood stay as they are: blocks would harm"), "{text}");
        let blocks = Picture { width: 1024, height: 1024, bytes: 1 << 20, blocks: true, asked: true };
        let all = [("mug.glb#wood", blocks), ("gone.png", blocks)].map(|(path, picture)| (path.to_owned(), picture));
        let better = review("mug.glb", &model, &all.into());
        let about_pictures = |finding: &&Finding| finding.cause.contains("texel") || finding.cause.contains("gone.png");
        let left: Vec<&Finding> = better.findings.iter().filter(about_pictures).collect();
        // The mannequin has no texture coordinates.
        assert!(left.len() == 1 && left[0].cause.contains("no texture coordinates"), "{left:?}");
    }
}
