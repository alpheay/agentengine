//! A model in words, for whoever cannot look at it.
use crate::clip::Clip;
use crate::rig::{Rig, Shown};
use crate::skeleton::Skeleton;
use crate::space;
use crate::space::By;
use agentengine_assets::{Alpha, LightKind, Model};
use agentengine_core::{Transform3D, Vec3};
use std::fmt::Write;

/// Describe a model as short text: size, direction, bones, clips, materials, what was left out of it and what
/// is probably wrong with it, each with a remedy.
pub fn describe(model: &Model) -> String {
    let rig = Rig::of(model);
    let mut text = String::new();
    let mut warnings = Vec::new();
    let points = points(model, &rig.show(&rig.skeleton.rest));
    let (low, high) = limits(&points);
    let size = high - low;
    // Writing to a string cannot fail.
    let _ = write_all(&mut text, model, &rig, size, &mut warnings);
    general(model, &rig, low, size, &mut warnings);
    if !model.notes.is_empty() {
        let _ = writeln!(text, "left out:");
        model.notes.iter().for_each(|note| text += &format!("  - {note}\n"));
    }
    if !warnings.is_empty() {
        let _ = writeln!(text, "warnings:");
        warnings.iter().for_each(|warning| text += &format!("  - {warning}\n"));
    }
    text
}

fn write_all(text: &mut String, model: &Model, rig: &Rig, size: Vec3, warnings: &mut Vec<String>) -> std::fmt::Result {
    writeln!(text, "size: {:.2} m wide, {:.2} m high, {:.2} m deep", size.x, size.y, size.z)?;
    writeln!(
        text,
        "faces: {}",
        facing(&rig.skeleton).map_or("unknown", |front| if front.z > 0.0 { "+Z" } else { "-Z" })
    )?;
    let triangles: u32 = model.meshes.iter().flat_map(|mesh| &mesh.surfaces).map(|surface| surface.indices / 3).sum();
    writeln!(text, "meshes: {}, with {} vertices and {triangles} triangles", model.meshes.len(), model.vertices)?;

    writeln!(text, "materials:")?;
    for (i, material) in model.materials.iter().enumerate() {
        write!(text, "  {}: {}", named(&material.name), material.color.to_html(false))?;
        write!(text, ", metallic {}, roughness {}", short(material.metallic), short(material.roughness))?;
        for image in material.image.iter().chain(material.normal_map.iter().map(|(image, _)| image)) {
            write!(text, ", {image}")?;
        }
        if let Some(finish) = model.finishes.get(i) {
            let kinds = [
                (finish.emission.is_some(), "shines"),
                (finish.unlit, "unlit"),
                (finish.double_sided, "double-sided"),
                (matches!(finish.alpha, Alpha::Mask(_)), "cut out"),
                (finish.alpha == Alpha::Blend, "see-through"),
            ];
            kinds.iter().filter(|(is, _)| *is).try_for_each(|(_, word)| write!(text, ", {word}"))?;
        }
        writeln!(text)?;
    }

    let joints: std::collections::BTreeSet<u32> =
        model.skins.iter().flat_map(|skin| skin.joints.iter().copied()).collect();
    writeln!(text, "nodes: {}, of which {} bend a mesh", rig.skeleton.len(), joints.len())?;
    tree(text, &rig.skeleton)?;
    if !model.morphs.is_empty() {
        let names: Vec<&str> = model.morphs.iter().flat_map(|morph| &morph.names).map(String::as_str).collect();
        writeln!(text, "morph targets: {}", names.join(", "))?;
    }
    for light in &model.lights {
        let kind = match light.kind {
            LightKind::Directional => "sun",
            LightKind::Point => "lamp",
            LightKind::Spot(..) => "spot",
        };
        writeln!(
            text,
            "light: {kind} at {}, intensity {}",
            rig.skeleton.bones[light.node as usize].name, light.intensity
        )?;
    }
    if !rig.clips.is_empty() {
        writeln!(text, "clips:")?;
    }
    for (clip, facts) in rig.clips.iter().zip(&rig.facts) {
        write!(text, "  {}: {:.2} s", clip.name, clip.length)?;
        if let Some(pace) = facts.pace {
            write!(text, ", suits {pace:.1} m/s")?;
        }
        let way = space::length(facts.travel.distance);
        if way > 0.0 {
            write!(text, ", travels {way:.2} m (`root = \"move\"` moves the entity by it)")?;
        }
        if facts.travel.turn != 0.0 {
            write!(text, ", turns {:.0} degrees", facts.travel.turn.to_degrees())?;
        }
        if !clip.events.is_empty() {
            let events: Vec<String> = clip.events.iter().map(|e| format!("{} {:.2}", e.name, e.time)).collect();
            write!(text, ", events: {}", events.join(", "))?;
        }
        writeln!(text)?;
        check_clip(rig, clip, size.y, warnings);
    }
    Ok(())
}

fn named(name: &str) -> &str {
    if name.is_empty() { "(no name)" } else { name }
}

fn short(number: f32) -> String {
    let text = format!("{number:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// More bones than this below a hand or a face are only counted.
const SHOWN: usize = 60;

fn tree(text: &mut String, skeleton: &Skeleton) -> std::fmt::Result {
    let depth =
        |bone: usize| std::iter::successors(skeleton.bones[bone].parent, |bone| skeleton.bones[*bone].parent).count();
    // The deepest bones go first when there are too many: fingers, not legs.
    let mut deepest = usize::MAX;
    while (0..skeleton.len()).filter(|bone| depth(*bone) < deepest).count() > SHOWN && deepest > 1 {
        deepest = (0..skeleton.len()).map(depth).filter(|depth| *depth < deepest).max().unwrap_or(1);
    }
    for (i, bone) in skeleton.bones.iter().enumerate().filter(|(i, _)| depth(*i) < deepest) {
        write!(text, "{}{}", "  ".repeat(depth(i) + 1), bone.name)?;
        let hidden = if depth(i) + 1 == deepest {
            (i + 1..skeleton.len()).filter(|k| skeleton.is_below(*k, i)).count()
        } else {
            0
        };
        writeln!(text, "{}", if hidden > 0 { format!(" (and {hidden} below)") } else { String::new() })?;
    }
    Ok(())
}

/// The way a body looks, from its left and right side.
fn facing(skeleton: &Skeleton) -> Option<Vec3> {
    // Left, up and forward: with left at -X, forward is -Z.
    crate::retarget::left(skeleton).map(|left| Vec3::UP.cross(left).by(-1.0))
}

fn general(model: &Model, rig: &Rig, low: Vec3, size: Vec3, warnings: &mut Vec<String>) {
    let height = size.y.max(size.x).max(size.z);
    if height > 20.0 || (height > 0.0 && height < 0.05) {
        let fix = if (100.0..400.0).contains(&height) { "It is probably in centimetres: " } else { "" };
        let scale = if height > 20.0 { 0.01 } else { 100.0 };
        warnings.push(format!("it is {height:.2} m large. {fix}write `scale = {scale}` below [figure] in its graph"));
    }
    if facing(&rig.skeleton).is_some_and(|front| front.z > 0.5) {
        warnings.push("it faces +Z, but forward is -Z. Write `turn = 180` below [figure] in its graph".into());
    }
    if let Some(node) = model.nodes.iter().find(|node| node.transform.basis.determinant() < 0.0) {
        warnings.push(format!("the node {} is mirrored. Apply its scale before the export", node.name));
    }
    for skin in &model.skins {
        let inside = |bone: usize| skin.joints.contains(&(bone as u32));
        let tops = skin.joints.iter().filter(|joint| {
            let above = std::iter::successors(rig.skeleton.bones[**joint as usize].parent, |bone| {
                rig.skeleton.bones[*bone].parent
            });
            !above.into_iter().any(inside)
        });
        let tops = tops.count();
        if tops > 1 {
            warnings.push(format!("{} has {tops} bones without a common root. Add one bone above them", skin.name));
        }
    }
    if rig.feet.is_some() && low.y < -0.03 * size.y {
        warnings.push(format!("it stands {:.2} m below the ground. Its feet should be at a height of 0", -low.y));
    }
    if model.skins.is_empty() && !model.animations.is_empty() && rig.skeleton.len() > 12 {
        warnings
            .push("nothing bends its meshes, only whole parts move. Export it with its skin if it is a body".into());
    }
}

fn check_clip(rig: &Rig, clip: &Clip, height: f32, warnings: &mut Vec<String>) {
    let (name, skeleton) = (&clip.name, &rig.skeleton);
    if clip.length <= 0.0 {
        return warnings.push(format!("{name} is a single pose. Give it at least two keys if it should move"));
    }
    if clip.size().0 == 0 {
        return warnings.push(format!("{name} moves nothing"));
    }
    let facts = &rig.facts[rig.find_clip(name).unwrap_or(0)];
    let (first, last) = (rig.sample(clip, 0.0), rig.sample(clip, clip.length));
    let back = facts.travel.at(clip.length, clip.length).affine_inverse();
    let gaps = (0..skeleton.len()).map(|bone| {
        let gap = back * last.position(skeleton, bone) - first.position(skeleton, bone);
        (space::length(gap), bone)
    });
    let widest = gaps.fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a });
    let once = ["jump", "attack", "death", "die", "hit", "land", "fall", "get", "start", "stop", "throw", "wave"];
    let once = once.iter().any(|word| name.to_lowercase().contains(word));
    if widest.0 > 0.03 * height && !once {
        warnings.push(format!(
            "{name} does not loop: {} jumps by {:.2} m at its end. Make the last key the same as the first, or play it once",
            skeleton.bones[widest.1].name, widest.0
        ));
    }
    if let Some(feet) = rig.feet {
        let mut deepest = (0.0f32, 0.0f32);
        for i in 0..=48 {
            let time = clip.length * i as f32 / 48.0;
            let pose = rig.sample(clip, time);
            for foot in feet {
                let sunk = skeleton.rest.position(skeleton, foot.toe).y - pose.position(skeleton, foot.toe).y;
                if sunk > deepest.0 {
                    deepest = (sunk, time);
                }
            }
        }
        if deepest.0 > 0.03 * height {
            warnings.push(format!("in {name} a foot goes {:.2} m into the ground at {:.2} s", deepest.0, deepest.1));
        }
    }
}

/// Where the vertices of a model are for what is shown.
pub(crate) fn points(model: &Model, shown: &Shown) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(model.vertices as usize);
    for (i, node) in model.nodes.iter().enumerate() {
        let Some(mesh) = node.mesh.map(|mesh| &model.meshes[mesh as usize]) else { continue };
        let (first, whole) = model.joints_of(i as u32);
        for surface in &mesh.surfaces {
            let influences = model.influences(surface);
            for (k, point) in model.points(surface).into_iter().enumerate() {
                let bends = influences.get(k).filter(|(_, weights)| weights[0] > 0.0).zip(first);
                out.push(match bends {
                    None => shown.matrices[whole as usize] * point,
                    Some(((joints, weights), first)) => {
                        let part = |(joint, weight): (&u16, &f32)| {
                            let matrix: &Transform3D = &shown.matrices[(first + u32::from(*joint)) as usize];
                            (*matrix * point).by(*weight)
                        };
                        joints.iter().zip(weights).map(part).fold(Vec3::ZERO, |a, b| a + b)
                    }
                });
            }
        }
    }
    out
}

pub(crate) fn limits(points: &[Vec3]) -> (Vec3, Vec3) {
    let first = points.first().copied().unwrap_or_default();
    points.iter().fold((first, first), |(low, high), p| (low.min(*p), high.max(*p)))
}
