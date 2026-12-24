//! Skins and animations of a glTF file.
use super::reader::Reader;
use super::source::{self, Document};
use super::surfaces::Streams;
use crate::figure::{Animation, Channel, Interpolation, Path, Skin};
use agentengine_core::{Basis, Fault, Result, Transform3D, Vec3};

/// `places` says where each node of the file is in the model.
pub(super) fn skins(reader: &Reader, places: &[Option<u32>]) -> Result<Vec<Skin>> {
    let place = |index: usize| places.get(index).copied().flatten();
    let document = reader.document;
    let read = |(index, skin): (usize, &source::Skin)| {
        let name = if skin.name.is_empty() { format!("skin{index}") } else { skin.name.clone() };
        let joints = skin.joints.iter().map(|joint| place(*joint)).collect::<Option<Vec<_>>>();
        let joints = joints.ok_or_else(|| {
            Fault::new(format!("a joint of {name} is in no scene")).fix("export the armature together with its mesh")
        })?;
        let inverse_binds = match skin.inverse_bind_matrices {
            None => vec![Transform3D::IDENTITY; joints.len()],
            Some(index) => reader.numbers::<16>(index, None)?.iter().map(matrix).collect(),
        };
        if inverse_binds.len() < joints.len() || inverse_binds.iter().any(|bind| !bind.is_finite()) {
            return Err(Fault::new(format!("{name} has no usable matrix for each joint")).fix("export the model again"));
        }
        let users =
            document.nodes.iter().enumerate().filter(|(_, node)| node.skin == Some(index) && node.mesh.is_some());
        Ok(Skin {
            name,
            nodes: users.filter_map(|(node, _)| place(node)).collect(),
            inverse_binds: inverse_binds[..joints.len()].to_vec(),
            joints,
        })
    };
    document.skins.iter().enumerate().map(read).collect()
}

/// Column by column, as glTF has it.
fn matrix(m: &[f32; 16]) -> Transform3D {
    let row = |i: usize| Vec3::new(m[i], m[4 + i], m[8 + i]);
    Transform3D { basis: Basis { rows: [row(0), row(1), row(2)] }, origin: Vec3::new(m[12], m[13], m[14]) }
}

/// A node may set the morph targets of its mesh. With several such nodes the first wins.
pub(super) fn rest_weights(document: &Document, places: &[Option<u32>], streams: &mut Streams) {
    for morph in &mut streams.morphs {
        let mut users =
            document.nodes.iter().zip(places).filter(|(node, at)| at.is_some() && node.mesh == Some(morph.mesh));
        let weights = users.find_map(|(node, _)| node.weights.as_ref());
        if let Some(weights) = weights.filter(|weights| weights.len() == morph.weights.len()) {
            morph.weights.clone_from(weights);
        }
    }
}

pub(super) fn animations(reader: &Reader, places: &[Option<u32>], streams: &mut Streams) -> Result<Vec<Animation>> {
    let mut made = Vec::with_capacity(reader.document.animations.len());
    for (index, animation) in reader.document.animations.iter().enumerate() {
        let name = if animation.name.is_empty() { format!("animation{index}") } else { animation.name.clone() };
        let read = channels(reader, animation, &name, places, streams)
            .map_err(|fault| Fault { cause: format!("animation {name}: {}", fault.cause), ..fault })?;
        let (channels, length) = read;
        let mut events = animation.extras.events.clone();
        events.retain(|event| event.time.is_finite());
        events.sort_by(|a, b| a.time.total_cmp(&b.time));
        made.push(Animation { name, length, channels, events });
    }
    Ok(made)
}

fn channels(
    reader: &Reader,
    animation: &source::Animation,
    name: &str,
    places: &[Option<u32>],
    streams: &mut Streams,
) -> Result<(Vec<Channel>, f32)> {
    let (mut channels, mut length) = (Vec::with_capacity(animation.channels.len()), 0.0f32);
    // Many channels share their times.
    let mut known_times = std::collections::BTreeMap::new();
    for channel in &animation.channels {
        let Some(index) = channel.target.node else {
            reader.note(format!("animation {name} moves something other than a node, which is left out"));
            continue;
        };
        let Some(node) = places.get(index).copied().flatten() else { continue };
        let path = match &*channel.target.path {
            "translation" => Path::Translation,
            "rotation" => Path::Rotation,
            "scale" => Path::Scale,
            "weights" => Path::Weights,
            other => {
                reader.note(format!("animation {name} changes {other}, which is left out"));
                continue;
            }
        };
        let broken = |what: &str| Fault::new(what).fix("export the model again");
        let sampler = animation.samplers.get(channel.sampler).ok_or_else(|| broken("a sampler is missing"))?;
        let interpolation = match sampler.interpolation.as_deref() {
            None | Some("LINEAR") => Interpolation::Linear,
            Some("STEP") => Interpolation::Step,
            Some("CUBICSPLINE") => Interpolation::Cubic,
            Some(other) => return Err(broken(&format!("the interpolation {other} is unknown"))),
        };
        let (times, count, last) = match known_times.get(&sampler.input) {
            Some(known) => *known,
            None => {
                let times = reader.numbers::<1>(sampler.input, None)?;
                let ordered = times.windows(2).all(|w| w[0][0] <= w[1][0]);
                let (Some([last]), true) = (times.last().copied(), ordered) else {
                    return Err(broken("its times are missing or not in order"));
                };
                if !(times[0][0] >= 0.0 && last.is_finite()) {
                    return Err(broken("its times are missing or not in order"));
                }
                let known = (streams.keys.len() as u32, times.len() as u32, last);
                streams.keys.extend(times.as_flattened());
                known_times.insert(sampler.input, known);
                known
            }
        };
        let targets = reader.document.nodes[index].mesh;
        let targets =
            streams.morphs.iter().find(|morph| Some(morph.mesh) == targets).map_or(0, |morph| morph.names.len());
        let values = match path {
            Path::Rotation => reader.numbers::<4>(sampler.output, None)?.into_flattened(),
            Path::Weights => reader.numbers::<1>(sampler.output, None)?.into_flattened(),
            _ => reader.numbers::<3>(sampler.output, None)?.into_flattened(),
        };
        let width = match path {
            Path::Rotation => 4,
            Path::Weights => targets,
            _ => 3,
        } * if interpolation == Interpolation::Cubic { 3 } else { 1 };
        if values.len() != width * count as usize || width == 0 || values.iter().any(|v| !v.is_finite()) {
            return Err(broken("it has not one usable value for each time"));
        }
        length = length.max(last);
        let first = streams.keys.len() as u32;
        streams.keys.extend(values);
        channels.push(Channel { node, path, interpolation, count, times, values: first });
    }
    Ok((channels, length))
}
