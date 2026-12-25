//! Makes a small, clean `.glb` out of files as artists and their tools leave them: the clips that a game needs under
//! good names and with few keys, no helper bones, one mesh for each material, small pictures, in metres, on the ground
//! and looking to -Z.
//!
//! `cargo run --release -p agentengine-animation --example tidy -- hero.glb --out assets/hero.glb --height 1.8`
//!
//! Without arguments it prints all options. The next file has the ones for a whole library of characters:
//!
//! ```toml
//! files = ["Knight.glb"]
//! out = "assets/knight.glb"
//! height = 1.8
//! motion = false                         # The clips are in a file of their own, for all characters.
//! drop = ["1H_Sword_Offhand"]
//! parts = { sword = "1H_Sword" }
//! ```
mod body;
mod colors;
mod file;
mod motion;
mod options;
mod picture;
#[cfg(test)]
mod tests;

use agentengine_animation::{Clip, Library, Rig, describe};
use agentengine_assets::{Finish, Gltf, Material, read_gltf};
use agentengine_core::{Fault, Result, jobs};
use body::{Body, Held, Shape};
use file::{Content, write};
use image::RgbaImage;
use motion::{Motion, reduce};
use options::Options;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.is_empty() || arguments.iter().any(|argument| argument == "--help") {
        println!("usage: tidy [OPTIONS.toml] [FILE.glb ...] [--OPTION VALUE ...]\n\n{}", Options::help());
        return ExitCode::from(2);
    }
    let options = match Options::of(&arguments) {
        Ok(options) => options,
        Err(faults) => {
            faults.iter().for_each(|fault| eprintln!("{fault}"));
            return ExitCode::from(2);
        }
    };
    match run(&options) {
        Ok(made) => {
            for (path, bytes) in &made.files {
                let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty());
                let written = folder.map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(path, bytes));
                if let Err(e) = written {
                    eprintln!("{}", Fault::from(e).at(path.display().to_string(), 0));
                    return ExitCode::FAILURE;
                }
            }
            print!("{}", made.report);
            ExitCode::SUCCESS
        }
        Err(fault) => {
            eprintln!("{fault}");
            ExitCode::FAILURE
        }
    }
}

struct Made {
    files: Vec<(PathBuf, Vec<u8>)>,
    report: String,
}

fn read(path: &str) -> Result<(Gltf, usize)> {
    let bytes = std::fs::read(path).map_err(|e| Fault::from(e).at(path, 0))?;
    let folder = Path::new(path).parent().unwrap_or(Path::new("")).to_owned();
    let name = Path::new(path).file_name().unwrap_or_default().to_string_lossy();
    let mut size = bytes.len();
    let gltf = read_gltf(&name, &bytes, |file| std::fs::read(folder.join(file)).ok()).map_err(|f| f.at(path, 0))?;
    // What lies beside a `.gltf` belongs to its size.
    if let Ok(files) = std::fs::read_dir(&folder)
        && path.ends_with(".gltf")
    {
        let stem = Path::new(path).file_stem().unwrap_or_default().to_owned();
        let own = files.flatten().filter(|f| f.path().extension().is_some_and(|e| e == "bin"));
        let own = own.filter(|f| f.path().file_stem() == Some(&stem));
        size += own.filter_map(|f| f.metadata().ok()).map(|m| m.len() as usize).sum::<usize>();
    }
    Ok((gltf, size))
}

fn run(options: &Options) -> Result<Made> {
    let mut files = Vec::new();
    for path in &options.files.0 {
        files.push((path.clone(), read(path)?));
    }
    let mut library = Library::new();
    let (first, others) = files.split_first().ok_or_else(|| Fault::new("there is no file to read"))?;
    let (gltf, _) = &first.1;
    library.add("model", &gltf.model);
    for (path, (gltf, _)) in others.iter().filter(|_| options.motion) {
        library.add_clips("model", path, &gltf.model)?;
    }
    let rig = library.rig("model").ok_or_else(|| Fault::new("the model is missing"))?;
    let clips = choose(rig, options)?;
    let moved: Vec<bool> =
        (0..rig.skeleton.len()).map(|bone| clips.iter().any(|(_, clip, _)| clip.moves(bone))).collect();
    let (mut body, mut held) = body::of(&gltf.model, rig, &moved, options)?;

    let motions: Vec<Motion> = jobs::map(&clips, |(name, clip, cut)| {
        let mut motion = reduce(rig, clip, &body, *cut, options.error);
        motion.name.clone_from(name);
        if options.backwards.0.contains(name) {
            motion.turn_round();
        }
        motion.length = cut[1] - cut[0];
        if options.footsteps && rig.pace(&clip.name).is_some() {
            let steps = rig.steps(clip).into_iter().flatten().filter(|time| (cut[0]..cut[1]).contains(time));
            let steps =
                steps.map(|time| if options.backwards.0.contains(name) { cut[1] - time } else { time - cut[0] });
            motion.events.extend(steps.map(|time| (time, "footstep".to_owned())));
        }
        for (event, times) in options.events.get(name).into_iter().flatten() {
            motion.events.retain(|(_, known)| known != event);
            motion.events.extend(times.0.iter().map(|time| (*time as f32, event.clone())));
        }
        motion.events.sort_by(|a, b| a.0.total_cmp(&b.0));
        motion
    });

    let model = &gltf.model;
    let finish = |i: usize| model.finishes.get(i).cloned().unwrap_or_default();
    let mut materials: Vec<(Material, Finish)> =
        model.materials.iter().enumerate().map(|(i, material)| (material.clone(), finish(i))).collect();
    materials.iter_mut().for_each(|(_, finish)| finish.double_sided &= !options.one_side);
    let folder = Path::new(&first.0).parent().unwrap_or(Path::new(""));
    let mut texels: BTreeMap<String, RgbaImage> = BTreeMap::new();
    if options.shapes || !held.is_empty() {
        for path in model.images() {
            texels.insert(path.to_owned(), picture::texels(path, gltf, folder)?);
        }
    }
    let found = colors::find(&body.shapes, &materials, &texels);
    for (name, wanted) in &options.apart {
        let surfaces = colors::take(&mut body.shapes, &materials, &texels, &found, wanted)
            .map_err(|fault| Fault { cause: format!("`apart.{name}`: {}", fault.cause), ..fault })?;
        let shape = Shape { name: name.clone(), bone: None, joints: Vec::new(), surfaces };
        held.push(Held { name: name.clone(), bone: String::new(), shape });
    }
    colors::split(&mut body.shapes, &mut materials, &texels, options);
    for (new, old) in &options.materials {
        let names: Vec<String> = materials.iter().map(|(material, _)| material.name.clone()).collect();
        let Some((material, _)) = materials.iter_mut().find(|(material, _)| material.name == *old) else {
            let advice = agentengine_reflect::closest(old, names.iter().map(String::as_str));
            return Err(Fault::new(format!("there is no material `{old}`")).fix(advice));
        };
        material.name.clone_from(new);
    }

    let out = PathBuf::from(&options.out);
    let stem = out.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    if let [shape] = &mut body.shapes[..] {
        shape.name.clone_from(&stem);
    }
    let whole = finished(Some(&body), &body.shapes, &materials, &texels, &motions, options)?;
    let mut made = vec![(out.clone(), whole.bytes)];
    let mut parts = Vec::new();
    for Held { name, bone, mut shape } in held {
        shape.surfaces.iter_mut().for_each(body::Surface::weld);
        let count = shape.count();
        let bytes = finished(None, &[shape], &materials, &texels, &[], options)?.bytes;
        let path = out.with_file_name(format!("{name}.glb"));
        parts.push((path.display().to_string(), bytes.len(), bone, count));
        made.push((path, bytes));
    }
    let report = report(options, &files, &made[0].1, &whole.told, &body, &motions, &found, &parts, rig, &clips)?;
    made.extend(whole.shared.map(|bytes| (PathBuf::from(&options.share), bytes)));
    Ok(Made { files: made, report })
}

/// The clips to write with their new names and the seconds to take.
fn choose<'a>(rig: &'a Rig, options: &Options) -> Result<Vec<(String, &'a Clip, [f32; 2])>> {
    if !options.motion {
        return Ok(Vec::new());
    }
    let mut chosen = Vec::new();
    if options.clips.is_empty() {
        chosen.extend(rig.clips.iter().map(|clip| (clip.name.clone(), &**clip)));
    }
    for (new, old) in &options.clips {
        let clip = rig.clip(old).ok_or_else(|| {
            let advice = agentengine_reflect::closest(old, rig.clips.iter().map(|clip| &*clip.name));
            Fault::new(format!("there is no clip `{old}`")).fix(advice)
        })?;
        chosen.push((new.clone(), clip));
    }
    let names: BTreeSet<&str> = chosen.iter().map(|(name, _)| &**name).collect();
    let mut named = options.cut.keys().chain(options.events.keys()).chain(&options.backwards.0);
    if let Some(name) = named.find(|name| !names.contains(&***name)) {
        let advice = agentengine_reflect::closest(name, names.into_iter());
        return Err(Fault::new(format!("`cut`, `events` or `backwards` name the clip `{name}`, which is not written"))
            .fix(advice));
    }
    let cut = |(name, clip): (String, &'a Clip)| {
        let whole = [0.0, clip.length];
        let cut = options.cut.get(&name).map_or(whole, |[a, b]| [*a as f32, (*b as f32).min(clip.length)]);
        (name, clip, if cut[0] < cut[1] { cut } else { whole })
    };
    Ok(chosen.into_iter().map(cut).collect())
}

/// One file with the materials and pictures that its shapes use, and what became of the pictures.
fn finished(
    body: Option<&Body>,
    shapes: &[Shape],
    materials: &[(Material, Finish)],
    texels: &BTreeMap<String, RgbaImage>,
    motions: &[Motion],
    options: &Options,
) -> Result<Finished> {
    let used: BTreeSet<usize> = shapes.iter().flat_map(|shape| &shape.surfaces).filter_map(|s| s.material).collect();
    let used: Vec<usize> = used.into_iter().collect();
    let shapes: Vec<Shape> = shapes
        .iter()
        .map(|shape| Shape {
            name: shape.name.clone(),
            bone: shape.bone,
            joints: shape.joints.clone(),
            surfaces: shape
                .surfaces
                .iter()
                .map(|s| body::Surface {
                    material: s.material.and_then(|m| used.iter().position(|used| *used == m)),
                    vertices: s.vertices.clone(),
                    corners: s.corners.clone(),
                })
                .collect(),
        })
        .collect();
    let materials: Vec<(Material, Finish)> = used.iter().map(|m| materials[*m].clone()).collect();
    let mut pictures = Vec::new();
    for (path, texels) in texels {
        let named = |(m, f): &(Material, Finish)| {
            let plain = [&m.image, &f.emission_image].into_iter().flatten().any(|p| p == path);
            let exact = m.normal_map.iter().map(|(p, _)| p).chain(&f.metallic_roughness_image);
            let exact = exact.chain(f.occlusion_image.iter().map(|(p, _)| p)).any(|p| p == path);
            (plain, exact)
        };
        let uses = materials.iter().map(named).fold((false, false), |a, b| (a.0 || b.0, a.1 || b.1));
        if uses != (false, false) {
            pictures.push(picture::pack(path, texels, uses.1, options)?);
        }
    }
    let told = pictures.iter().map(|p| {
        let [[a, b], [c, d]] = p.sizes;
        format!("{}: {a}x{b} -> {c}x{d} {}, {}", p.name, p.mime.trim_start_matches("image/"), size(p.bytes.len()))
    });
    let told = told.collect();
    let bones = body.map_or(&[][..], |body| &body.bones);
    let share = (!options.share.is_empty()).then(|| way(&options.out, &options.share));
    let shared = pictures.first().filter(|_| share.is_some()).map(|picture| picture.bytes.clone());
    if share.is_some() && pictures.len() > 1 {
        return Err(Fault::new(format!("the model has {} pictures, and `share` is one", pictures.len()))
            .fix("leave out `share`, so that they are inside of the model"));
    }
    let content = Content { bones, shapes: &shapes, materials, pictures, motions, share };
    Ok(Finished { bytes: write(&content), told, shared })
}

/// A written file, what became of its pictures, and the picture that is not inside.
struct Finished {
    bytes: Vec<u8>,
    told: Vec<String>,
    shared: Option<Vec<u8>>,
}

/// How a file names another one: `../textures/a.webp` for `assets/models/b.glb` and `assets/textures/a.webp`.
fn way(from: &str, to: &str) -> String {
    let (from, to): (Vec<&str>, Vec<&str>) = (from.split('/').collect(), to.split('/').collect());
    let same = from.iter().zip(&to).take_while(|(a, b)| a == b).count().min(to.len() - 1);
    let up = from.len().saturating_sub(same + 1);
    [vec![".."; up], to[same..].to_vec()].concat().join("/")
}

fn size(bytes: usize) -> String {
    if bytes < 100_000 { format!("{:.1} KB", bytes as f64 / 1e3) } else { format!("{:.0} KB", bytes as f64 / 1e3) }
}

/// What was done, with the numbers of the written file and not of what was meant.
fn report(
    options: &Options,
    files: &[(String, (Gltf, usize))],
    bytes: &[u8],
    pictures: &[String],
    body: &Body,
    motions: &[Motion],
    found: &[colors::Found],
    parts: &[(String, usize, String, (usize, usize))],
    rig: &Rig,
    clips: &[(String, &Clip, [f32; 2])],
) -> Result<String> {
    use std::fmt::Write;
    let mut text = String::new();
    let written = read_gltf(&options.out, bytes, |_| None).map_err(|fault| fault.at(&*options.out, 0))?.model;
    let model = &files[0].1.0.model;
    let before: usize = files.iter().map(|(_, (_, size))| size).sum();
    // Writing to a string cannot fail.
    let mut line = |line: String| {
        let _ = writeln!(text, "{line}");
    };
    let names: Vec<&str> = files.iter().map(|(path, _)| &**path).collect();
    let share = 100.0 * bytes.len() as f64 / before.max(1) as f64;
    line(format!("{} -> {}: {} -> {} ({share:.1}%)", names.join(" + "), options.out, size(before), size(bytes.len())));
    let place = body.place;
    let turned = 2.0 * place.turn.y.atan2(place.turn.w).to_degrees();
    line(format!(
        "placed: scale {}, turned by {turned:.0} degrees, moved by [{:.3}, {:.3}, {:.3}]",
        place.scale, place.offset.x, place.offset.y, place.offset.z
    ));
    line(format!("size: {:.2} m wide, {:.2} m high, {:.2} m deep", body.size.x, body.size.y, body.size.z));
    let lost = if body.lost.is_empty() { String::new() } else { format!(", without {}", body.lost.join(", ")) };
    line(format!("nodes: {} -> {}{lost}", model.nodes.len(), written.nodes.len()));
    let faces = |model: &agentengine_assets::Model| {
        let surfaces = || model.meshes.iter().flat_map(|mesh| &mesh.surfaces);
        (surfaces().count(), model.vertices, surfaces().map(|s| s.indices / 3).sum::<u32>())
    };
    let ((a, b, c), (d, e, f)) = (faces(model), faces(&written));
    line(format!("surfaces: {a} -> {d}, vertices: {b} -> {e}, triangles: {c} -> {f}"));
    pictures.iter().for_each(|picture| line(format!("picture {picture}")));
    let lost = [
        (!model.morphs.is_empty() && options.shapes, "morph targets"),
        (!model.lights.is_empty(), "lights"),
        (model.uv2, "a second pair of texture coordinates"),
        (model.meshes.iter().flat_map(|m| &m.surfaces).any(|s| !s.lods.is_empty()), "levels of detail"),
    ];
    lost.iter().filter(|(is, _)| *is).for_each(|(_, what)| line(format!("left out: {what}")));

    if !motions.is_empty() {
        let last = Rig::of(&written);
        line(format!("clips: {}, no bone more than {} mm from its place", motions.len(), options.error));
        for (motion, (_, clip, cut)) in motions.iter().zip(clips) {
            let widest = compare(rig, (*clip, cut[0], options.backwards.0.contains(&motion.name)), &last, motion, body);
            let mut out = format!(
                "  {}: {:.2} s, {} -> {} keys, at most {widest:.2} mm away",
                motion.name,
                motion.length,
                motion.before,
                motion.keys()
            );
            if let Some(pace) = rig.pace(&clip.name).filter(|_| body.place.scale > 0.0) {
                let pace = pace * body.place.scale;
                out += &format!(", suits {pace:.2} m/s");
            }
            let events: Vec<String> = motion.events.iter().map(|(time, name)| format!("{name} {time:.2}")).collect();
            if !events.is_empty() {
                out += &format!(", events: {}", events.join(", "));
            }
            line(out);
        }
    }
    if !found.is_empty() {
        line("colours, for `colors`:".to_owned());
        for heap in found.iter().take(16) {
            let bones: Vec<&str> = heap.bones.iter().map(|bone| &*body.bones[*bone].name).collect();
            let at = if bones.is_empty() { String::new() } else { format!(", on {}", bones.join(", ")) };
            line(format!("  #{}: {:.1}%{at}", heap.color.to_html(false), 100.0 * heap.share));
        }
    }
    for (path, bytes, bone, (_, triangles)) in parts {
        let at = if bone.is_empty() { String::new() } else { format!(", attached = {{ bone = \"{bone}\" }}") };
        line(format!("part {path}: {}, {triangles} triangles{at}", size(*bytes)));
    }
    let told = describe(&written);
    if let Some(at) = told.find("warnings:") {
        line(told[at..].trim_end().to_owned());
    }
    Ok(text)
}

/// How far the written clip is from the one that was read, at any bone and moment, in millimetres.
fn compare(rig: &Rig, (clip, from, back): (&Clip, f32, bool), last: &Rig, motion: &Motion, body: &Body) -> f64 {
    let Some(new) = last.clip(&motion.name) else { return f64::INFINITY };
    let steps = (motion.length * 60.0).ceil().max(1.0) as usize;
    let mut widest = 0.0f64;
    for i in 0..=steps {
        let time = motion.length * i as f32 / steps as f32;
        let passed = if back { motion.length - time } else { time };
        let (old, new) = (rig.sample(clip, from + passed), last.sample(new, time));
        let own =
            |(old_bone, bone): (&usize, &body::Bone)| body.place.bone(&old.bones[*old_bone], bone.parent.is_none());
        let old: Vec<_> = body.olds.iter().zip(&body.bones).map(own).collect();
        let new: Vec<_> =
            body.bones.iter().map(|b| new.bones[last.skeleton.find(&b.name).unwrap_or_default()]).collect();
        let pairs = motion::points(&body.bones, &old).into_iter().zip(motion::points(&body.bones, &new));
        widest = pairs.fold(widest, |widest, (a, b)| widest.max((a - b).length()));
    }
    1000.0 * widest
}
