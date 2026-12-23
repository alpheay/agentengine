use super::*;
use agentengine_core::jobs::map;
use naga::back::msl;
use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
};

/// A smaller library costs more for its types than for its content.
const LEAST: usize = 96 << 10;

/// The places of the resources, in the order in which wgpu-hal binds them.
fn places(kind: naga::ShaderStage, groups: &[Vec<BindGroupLayoutEntry>]) -> msl::EntryPointResources {
    let stage = match kind {
        naga::ShaderStage::Vertex => ShaderStages::VERTEX,
        naga::ShaderStage::Fragment => ShaderStages::FRAGMENT,
        _ => ShaderStages::COMPUTE,
    };
    let (mut buffers, mut textures, mut samplers) = (0, 0, 0);
    let next = |n: &mut u8| {
        *n += 1;
        *n - 1
    };
    let mut out = msl::EntryPointResources::default();
    for (group, entries) in groups.iter().enumerate() {
        let mut entries: Vec<_> = entries.iter().filter(|e| e.visibility.contains(stage)).collect();
        entries.sort_by_key(|e| e.binding);
        for e in entries {
            let mut target = msl::BindTarget::default();
            match e.ty {
                BindingType::Buffer { ty, .. } => {
                    target.buffer = Some(next(&mut buffers));
                    target.mutable = matches!(ty, BufferBindingType::Storage { read_only: false });
                }
                BindingType::Sampler(_) => {
                    target.sampler = Some(msl::BindSamplerTarget::Resource(next(&mut samplers)));
                }
                BindingType::StorageTexture { access, .. } => {
                    target.texture = Some(next(&mut textures));
                    target.mutable = access != StorageTextureAccess::ReadOnly;
                }
                _ => target.texture = Some(next(&mut textures)),
            }
            out.resources.insert(naga::ResourceBinding { group: group as u32, binding: e.binding }, target);
        }
    }
    // Naga declares the lengths of buffers even where nothing reads them.
    out.sizes_buffer = Some(buffers);
    out
}
/// Whether one of the names that become items could be taken for a helper of naga.
fn like_a_helper(m: &naga::Module) -> bool {
    let types = m.types.iter().map(|(_, x)| &x.name);
    let names = types
        .chain(m.constants.iter().map(|(_, x)| &x.name))
        .chain(m.overrides.iter().map(|(_, x)| &x.name))
        .chain(m.global_variables.iter().map(|(_, x)| &x.name))
        .chain(m.functions.iter().map(|(_, x)| &x.name));
    names.flatten().chain(m.entry_points.iter().map(|x| &x.name)).any(|name| name.starts_with("naga_"))
}
fn reads_a_length(m: &naga::Module) -> bool {
    let functions = m.functions.iter().map(|(_, f)| f).chain(m.entry_points.iter().map(|e| &e.function));
    functions.flat_map(|f| f.expressions.iter()).any(|(_, e)| matches!(e, naga::Expression::ArrayLength(_)))
}
/// The source of one entry point and its name in there.
fn write(stage: &Stage) -> Result<(String, String)> {
    use naga::proc::BoundsCheckPolicy as Check;
    if !matches!(stage.kind, naga::ShaderStage::Vertex | naga::ShaderStage::Fragment) {
        return Err(fault(format!("{} is not a vertex or fragment shader", stage.entry)));
    }
    if like_a_helper(stage.module) {
        return Err(fault("A name starts with naga_"));
    }
    let constants = stage.constants.iter().cloned().collect();
    let entry = Some((stage.kind, stage.entry));
    let (module, info) = naga::back::pipeline_constants::process_overrides(stage.module, stage.info, entry, &constants)
        .map_err(fault)?;
    if reads_a_length(&module) {
        return Err(fault(format!("{} reads the length of a buffer", stage.entry)));
    }
    let options = msl::Options {
        // All that our shaders need. The library itself gets the newest version, from wgpu.
        lang_version: (2, 4),
        per_entry_point_map: [(stage.entry.to_owned(), places(stage.kind, stage.groups))].into_iter().collect(),
        fake_missing_bindings: false,
        bounds_check_policies: naga::proc::BoundsCheckPolicies {
            index: Check::Restrict,
            buffer: Check::Restrict,
            image_load: Check::Restrict,
            binding_array: Check::Unchecked,
        },
        ..Default::default()
    };
    let pipeline = msl::PipelineOptions {
        entry_point: Some((stage.kind, stage.entry.to_owned())),
        vertex_pulling_transform: false,
        ..Default::default()
    };
    let (source, info) = msl::write_string(&module, &info, &options, &pipeline).map_err(fault)?;
    let name = info.entry_point_names.into_iter().next().ok_or_else(|| fault("No entry point"))?;
    let source = without_lengths(&source).ok_or_else(|| fault("A name looks like the lengths of naga"))?;
    Ok((source, name.map_err(fault)?))
}
/// wgpu does not pass on the lengths of buffers to such a library. Naga reads them only to clamp
/// an index into an array without a fixed length, so let those be as long as they can be.
/// `None` if the shader has a name of its own that looks like them.
fn without_lengths(source: &str) -> Option<String> {
    let of_a_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut parts = source.split("_buffer_sizes");
    let mut out = parts.next()?.to_owned();
    for part in parts {
        if out.ends_with(of_a_name) {
            return None;
        }
        if [",", ")", "\n)", " [["].iter().any(|end| part.starts_with(end)) {
            // A parameter or an argument of a function.
            out.push_str("_buffer_sizes");
            out.push_str(part);
            continue;
        }
        let number = part.strip_prefix(".size")?;
        let rest = number.trim_start_matches(|c: char| c.is_ascii_digit());
        if rest.len() == number.len() || rest.starts_with(of_a_name) {
            return None;
        }
        out.push_str("4294967295u");
        out.push_str(rest);
    }
    Some(out)
}
fn key(text: &str) -> u128 {
    let half = |seed: u8| {
        let mut h = DefaultHasher::new();
        (seed, text).hash(&mut h);
        u128::from(h.finish())
    };
    half(0) << 64 | half(1)
}

/// A struct, a constant or a function, under a name that says what it contains.
struct Item {
    key: u128,
    name: String,
    text: String,
}
/// Take a source of naga apart. Equal items of two sources get equal names, because a name
/// includes the hash of the text, in which the items before it have such names already.
fn items(source: &str) -> Result<Vec<Item>> {
    let mut names = HashMap::<&str, String>::new();
    let mut out = vec![];
    let mut start = None;
    let mut at = 0;
    for line in source.split_inclusive('\n') {
        let (from, text) = (at, line.trim_end());
        at += line.len();
        let skipped = text.is_empty() || ["#include", "//", "using "].iter().any(|s| text.starts_with(s));
        if start.is_none() && skipped {
            continue;
        }
        let begun = *start.get_or_insert(from);
        if !(text.starts_with('}') || begun == from && text.ends_with(';')) {
            continue;
        }
        start = None;
        let item = &source[begun..at];
        let head = if item.starts_with("typedef") { item } else { &item[..item.find(['{', '=', '(']).unwrap_or(0)] };
        let name = words(head).last().map(|(_, w)| w).ok_or_else(|| fault("An item without a name"))?;
        let renamed = rename(item, &names);
        let key = key(&renamed);
        // The helpers of naga are overloads of one name, the same in every source.
        let unique = if name.starts_with("naga_") { name.to_owned() } else { format!("{name}_x{key:032x}") };
        let text = rename(&renamed, &HashMap::from([(name, unique.clone())]));
        names.insert(name, unique.clone());
        out.push(Item { key, name: unique, text });
    }
    start.map_or(Ok(out), |_| Err(fault("An item without an end")))
}
/// The names in a text and where they start, without the members after a dot.
fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let inside = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut at = 0;
    std::iter::from_fn(move || {
        loop {
            let from = at + text[at..].find(inside)?;
            at = text[from..].find(|c| !inside(c)).map_or(text.len(), |n| from + n);
            if !text[..from].ends_with('.') && !text.as_bytes()[from].is_ascii_digit() {
                return Some((from, &text[from..at]));
            }
        }
    })
}
fn rename(text: &str, names: &HashMap<&str, String>) -> String {
    let members = text.starts_with("struct");
    let mut out = String::with_capacity(text.len() * 2);
    let mut done = 0;
    let mut line = 0;
    for (at, word) in words(text) {
        // In a struct only the type at the start of a line is a name from outside.
        let fresh = text[line..at].contains('\n') || line == 0;
        if members && !fresh {
            continue;
        }
        line = at;
        if let Some(name) = names.get(word) {
            out.push_str(&text[done..at]);
            out.push_str(name);
            done = at + word.len();
        }
    }
    out + &text[done..]
}

/// Sources that follow each other share most, so a library is a run of them. The largest
/// library is as small as possible: the pipelines wait for the last one.
fn split(sources: &[Vec<Item>], most: usize) -> Vec<&[Vec<Item>]> {
    let fill = |limit: usize| {
        let (mut out, mut from, mut size, mut known) = (vec![], 0, 0, HashSet::new());
        for (i, items) in sources.iter().enumerate() {
            let more: usize = items.iter().filter(|x| !known.contains(&x.key)).map(|x| x.text.len()).sum();
            if i > from && size + more > limit {
                out.push(&sources[from..i]);
                (from, size) = (i, items.iter().map(|x| x.text.len()).sum());
                known.clear();
            } else {
                size += more;
            }
            known.extend(items.iter().map(|x| x.key));
        }
        out.push(&sources[from..]);
        out
    };
    let (mut low, mut high) = (LEAST, LEAST);
    while fill(high).len() > most {
        (low, high) = (high, high * 2);
    }
    while high - low > LEAST / 16 {
        let middle = low.midpoint(high);
        if fill(middle).len() > most { low = middle } else { high = middle }
    }
    fill(high)
}

#[allow(unsafe_code)]
fn library(device: &Device, sources: &[Vec<Item>]) -> Result<Vec<Entry>> {
    let mut known = HashSet::new();
    let mut text = String::from("#include <metal_stdlib>\n#include <simd/simd.h>\nusing metal::uint;\n");
    for item in sources.iter().flatten().filter(|x| known.insert(x.key)) {
        text.push_str(&item.text);
    }
    let names: Vec<_> = sources.iter().filter_map(|s| Some(s.last()?.name.clone())).collect();
    let entry = |name: &String| PassthroughShaderEntryPoint { name: name.clone().into(), workgroup_size: (0, 0, 0) };
    let internal = device.push_error_scope(ErrorFilter::Internal);
    let scope = device.push_error_scope(ErrorFilter::Validation);
    // SAFETY: wgpu checks nothing in such a source. What it would check holds because
    // - the source is valid and its loops end: `write` has it from naga, for a module that naga's
    //   validator accepted. That `info` belongs to the module is a promise to `Gpu::bundle`.
    // - each resource is where wgpu-hal binds it: `places` counts as wgpu-hal does, for the
    //   groups of the pipeline's layout, which the caller of `Gpu::bundle` promises.
    // - an index into a texture, a vector or an array of fixed length is clamped: by naga.
    // - an index into another array is inside its buffer: the caller of `Gpu::bundle` promises it.
    // - nothing reads the lengths of buffers, which are not bound: `write` refuses `arrayLength`
    //   and `without_lengths` takes out the other reads.
    let module = unsafe {
        device.create_shader_module_passthrough(ShaderModuleDescriptorPassthrough {
            label: Some("bundle"),
            entry_points: names.iter().map(entry).collect(),
            msl: Some(text.into()),
            ..Default::default()
        })
    };
    match block_on(scope.pop()).or(block_on(internal.pop())) {
        Some(e) => Err(fault(e)),
        None => Ok(names.into_iter().map(|name| Entry { module: module.clone(), name }).collect()),
    }
}

pub fn bundle(device: &Device, entries: &Entries, stages: &[Stage]) -> Result<Vec<Entry>> {
    let written = map(stages, |stage| {
        let (source, name) = write(stage)?;
        Ok((key(&source), source, name))
    });
    let written = written.into_iter().collect::<Result<Vec<_>>>()?;
    // Copies, because another thread can forget an entry in the meantime.
    let mut ready: HashMap<_, _> = {
        let known = entries.lock().expect("entry lock");
        written.iter().filter_map(|w| Some((w.0, known.get(&w.0)?.clone()))).collect()
    };
    let mut seen = HashSet::new();
    let fresh: Vec<_> = written.iter().filter(|w| !ready.contains_key(&w.0) && seen.insert(w.0)).collect();
    let sources = map(&fresh, |(_, source, name)| {
        let items = items(source)?;
        let last = items.last().is_some_and(|x| x.name.starts_with(&format!("{name}_x")));
        last.then_some(items).ok_or_else(|| fault("The entry point is not the last item"))
    });
    let sources = sources.into_iter().collect::<Result<Vec<_>>>()?;
    if !sources.is_empty() {
        let threads = std::thread::available_parallelism().map_or(8, |n| n.get());
        let made = map(&split(&sources, threads), |part| library(device, part));
        let made = made.into_iter().collect::<Result<Vec<_>>>()?;
        ready.extend(fresh.iter().map(|w| w.0).zip(made.into_iter().flatten()));
        let made = fresh.iter().map(|w| (w.0, ready[&w.0].clone()));
        entries.lock().expect("entry lock").extend(made);
    }
    Ok(written.iter().map(|w| ready[&w.0].clone()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn equal_items_are_shared_and_different_ones_are_not() {
        let source = |on: &str, body: &str| {
            format!(
                "// language: metal2.4\n#include <metal_stdlib>\nusing metal::uint;\n\nstruct Row {{\n    metal::float4 light;\n}};\n\
                 typedef Row type_3[1];\nconstant bool ON = {on};\n\nint naga_f2i32(float value) {{\n    return {{}};\n}}\n\
                 float light(\n    Row row\n) {{\n    return row.light.x;\n}}\nfloat fog() {{\n    return ON ? 1.5e3 : 0.0;\n}}\n\
                 fragment float4 fs(\n  device type_3 const& rows [[buffer(0)]]\n) {{\n    return {body};\n}}\n"
            )
        };
        let a = items(&source("true", "light(rows[0]) + fog()")).unwrap();
        let b = items(&source("false", "light(rows[0]) + fog()")).unwrap();
        let same: Vec<_> = a.iter().zip(&b).map(|(a, b)| a.key == b.key).collect();
        // The function that reads the constant differs with it, and so does its caller.
        assert_eq!(same, [true, true, false, true, true, false, false]);
        assert!(a[4].text.contains("return row.light.x;"), "members keep their names: {}", a[4].text);
        assert!(a[0].text.contains("metal::float4 light;"));
        assert_eq!(a[3].name, "naga_f2i32");
        assert!(a[6].text.contains(&a[4].name) && a[6].text.contains(&a[5].name) && a[6].text.contains(&a[1].name));
        assert!(items("float broken() {\n").is_err());
    }
    /// Two groups with gaps between the bindings, one of them for the other stage only.
    #[test]
    fn a_bundle_draws_what_wgpu_draws() -> Result<()> {
        const SOURCE: &str = "override ON = false;
            struct Row { lights: array<vec4f, 2>, after: vec4f }
            @group(0) @binding(3) var<storage, read> rows: array<Row>;
            @group(0) @binding(1) var<uniform> tint: vec4f;
            @group(1) @binding(2) var<uniform> more: vec4f;
            @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
                return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, tint.w, 1.0);
            }
            fn mixed(row: vec4f) -> vec4f { if ON { return row * more; } return row + more; }
            @fragment fn fs() -> @location(0) vec4f { return mixed(rows[1].lights[u32(tint.y) + 2u]) + tint; }";
        let gpu = Gpu::headless()?;
        let module = naga::front::wgsl::parse_str(SOURCE).map_err(fault)?;
        let info = naga::valid::Validator::new(Default::default(), naga::valid::Capabilities::all())
            .validate(&module)
            .map_err(fault)?;
        let entry = |binding, visibility, ty| BindGroupLayoutEntry {
            binding,
            visibility,
            ty: BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let groups = [
            vec![
                entry(3, ShaderStages::FRAGMENT, BufferBindingType::Storage { read_only: true }),
                entry(1, ShaderStages::VERTEX_FRAGMENT, BufferBindingType::Uniform),
            ],
            vec![entry(2, ShaderStages::FRAGMENT, BufferBindingType::Uniform)],
        ];
        let layouts = groups
            .each_ref()
            .map(|entries| gpu.device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries }));
        let layout = gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layouts[0]), Some(&layouts[1])],
            immediate_size: 0,
        });
        let buffer = |values: &[f32]| {
            let usage = BufferUsages::UNIFORM | BufferUsages::STORAGE;
            initialized(&gpu, "values", bytemuck::cast_slice(values), usage)
        };
        // The index is one past the two lights. The value after them must not be read.
        let mut values = [9.; 24];
        values[16..20].copy_from_slice(&[0.25, 0.5, 0.125, 1.]);
        let rows = buffer(&values)?;
        let (tint, more) = (buffer(&[0.125, 0., 0.25, 0.5])?, buffer(&[0.5, 0.25, 0.5, 0.])?);
        let bind = |layout, entries: &[(u32, &Buffer)]| {
            let entries: Vec<_> = entries
                .iter()
                .map(|(binding, b)| BindGroupEntry { binding: *binding, resource: b.as_entire_binding() })
                .collect();
            gpu.device.create_bind_group(&BindGroupDescriptor { label: None, layout, entries: &entries })
        };
        let bound = [bind(&layouts[0], &[(1, &tint), (3, &rows)]), bind(&layouts[1], &[(2, &more)])];
        let plain = gpu
            .device
            .create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(SOURCE.into()) });
        let draw = |vertex: (&ShaderModule, &str), pixel: (&ShaderModule, &str), constants: &[(&str, f64)]| {
            let options = PipelineCompilationOptions { constants, ..Default::default() };
            let pipeline = gpu.device.create_render_pipeline(&RenderPipelineDescriptor {
                label: None,
                layout: Some(&layout),
                vertex: VertexState {
                    module: vertex.0,
                    entry_point: Some(vertex.1),
                    compilation_options: options.clone(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(FragmentState {
                    module: pixel.0,
                    entry_point: Some(pixel.1),
                    compilation_options: options,
                    targets: &[Some(HDR.into())],
                }),
                multiview_mask: None,
                cache: None,
            });
            let target = Target::new(&gpu, 4, 4, 1)?;
            let mut graph = Graph::new(&gpu, 0)?;
            {
                let mut pass = graph.render("draw", &[Some(target.color_attachment(Color::BLACK))], None);
                pass.set_pipeline(&pipeline);
                for (i, group) in bound.iter().enumerate() {
                    pass.set_bind_group(i as u32, group, &[]);
                }
                pass.draw(0..3, 0..1);
            }
            graph.submit(&gpu)?.wait(&gpu)?;
            target.read_back(&gpu)
        };
        let on = [("ON".to_owned(), 1.)];
        let stage =
            |kind, entry, constants| Stage { module: &module, info: &info, kind, entry, constants, groups: &groups };
        let (vertex, pixel) = (naga::ShaderStage::Vertex, naga::ShaderStage::Fragment);
        let stages =
            [stage(vertex, "vs", &[][..]), stage(pixel, "fs", &[]), stage(vertex, "vs", &on), stage(pixel, "fs", &on)];
        // SAFETY: the rows and the groups are those below, and the one index is in range.
        #[allow(unsafe_code)]
        let bundle = || unsafe { gpu.bundle(&stages) };
        let made = bundle().expect("this Mac takes a library");
        assert_eq!(made[0].name, made[2].name, "a constant that a stage does not read makes no second one");
        assert_ne!(made[1].name, made[3].name);
        let parts = |i: usize| (&made[i].module, made[i].name.as_str());
        let pictures = [
            (draw(parts(0), parts(1), &[])?, draw((&plain, "vs"), (&plain, "fs"), &[])?),
            (draw(parts(2), parts(3), &[])?, draw((&plain, "vs"), (&plain, "fs"), &[("ON", 1.)])?),
        ];
        assert!(pictures.iter().all(|(ours, theirs)| ours == theirs), "{pictures:?}");
        assert_ne!(pictures[0].0, pictures[1].0);
        let known = gpu.entries.lock().unwrap().len();
        gpu.forget(&made[..1]);
        assert_eq!(gpu.entries.lock().unwrap().len(), known - 1, "a failed entry is made again");
        assert_eq!(bundle().expect("made again")[0].name, made[0].name);
        let (text, _) = write(&stages[1])?;
        assert!(text.contains("), 1u)]") && !text.contains("_buffer_sizes.size"), "{text}");
        gpu.check()
    }
    /// What a bundle says to one entry point of a shader without bind groups in its layout.
    fn bundled(gpu: &Gpu, source: &str, kind: naga::ShaderStage, groups: &[Vec<BindGroupLayoutEntry>]) -> Result<bool> {
        let module = naga::front::wgsl::parse_str(source).map_err(fault)?;
        let info = naga::valid::Validator::new(Default::default(), naga::valid::Capabilities::all())
            .validate(&module)
            .map_err(fault)?;
        let stage = Stage { module: &module, info: &info, kind, entry: "main", constants: &[], groups };
        // SAFETY: nothing draws with it.
        #[allow(unsafe_code)]
        let entries = unsafe { gpu.bundle(&[stage]) };
        Ok(entries.is_some())
    }
    #[test]
    fn a_compute_shader_is_left_to_wgpu() -> Result<()> {
        let source = "@compute @workgroup_size(1) fn main() {}";
        assert!(!bundled(&Gpu::headless()?, source, naga::ShaderStage::Compute, &[])?);
        Ok(())
    }
    #[test]
    fn a_shader_that_reads_a_length_is_left_to_wgpu() -> Result<()> {
        let gpu = Gpu::headless()?;
        let rows = BindGroupLayoutEntry {
            binding: 0,
            visibility: ShaderStages::FRAGMENT,
            ty: BindingType::Buffer {
                ty: BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let source = |body: &str| {
            format!(
                "@group(0) @binding(0) var<storage, read> rows: array<f32>;
                 fn length() -> f32 {{ return f32(arrayLength(&rows)); }}
                 @fragment fn main() -> @location(0) vec4f {{ return vec4f({body}); }}
                 @fragment fn other() -> @location(0) vec4f {{ return vec4f(length()); }}"
            )
        };
        let pixel = naga::ShaderStage::Fragment;
        assert!(!bundled(&gpu, &source("length()"), pixel, &[vec![rows]])?);
        assert!(bundled(&gpu, &source("rows[1]"), pixel, &[vec![rows]])?, "only what the entry point reaches counts");
        Ok(())
    }
    #[test]
    fn a_name_like_a_helper_of_naga_is_left_to_wgpu() -> Result<()> {
        let gpu = Gpu::headless()?;
        let source = |name: &str| {
            format!(
                "fn {name}() -> f32 {{ return 1.0; }}
                 @fragment fn main() -> @location(0) vec4f {{ return vec4f({name}()); }}"
            )
        };
        assert!(!bundled(&gpu, &source("naga_f2i32"), naga::ShaderStage::Fragment, &[])?);
        assert!(bundled(&gpu, &source("f2i32"), naga::ShaderStage::Fragment, &[])?);
        Ok(())
    }
    #[test]
    fn only_the_lengths_of_naga_are_replaced() -> Result<()> {
        let naga = "constant _mslBufferSizes& _buffer_sizes\n) { f(_buffer_sizes) + min(unsigned(i), (_buffer_sizes.size12 - 0 - 16) / 16)";
        let ours = "constant _mslBufferSizes& _buffer_sizes\n) { f(_buffer_sizes) + min(unsigned(i), (4294967295u - 0 - 16) / 16)";
        assert_eq!(without_lengths(naga).as_deref(), Some(ours));
        for wrong in
            ["app_buffer_sizes.size0", "_buffer_sizes.size_value", "_buffer_sizes.size0_", "S _buffer_sizes = s;"]
        {
            assert_eq!(without_lengths(wrong), None, "{wrong}");
        }
        let gpu = Gpu::headless()?;
        let source = |name: &str| {
            format!(
                "struct Sizes {{ size0: f32 }}
                 @fragment fn main(@builtin(position) at: vec4f) -> @location(0) vec4f {{
                     var {name} = Sizes(at.x);
                     {name}.size0 += 1.0;
                     return vec4f({name}.size0);
                 }}"
            )
        };
        for (name, taken) in [("app_buffer_sizes", false), ("_buffer_sizes", false), ("app_sizes", true)] {
            assert_eq!(bundled(&gpu, &source(name), naga::ShaderStage::Fragment, &[])?, taken, "{name}");
        }
        Ok(())
    }
}
