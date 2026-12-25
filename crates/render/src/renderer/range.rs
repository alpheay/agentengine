//! Whether a shader can draw into a scene that holds light, see `include/range.wgsl` and [`crate::Range`].
//!
//! All of the engine can. One of a game that ends in a color of its own would show there as light, much too dark or much
//! too bright, so it is a fault when its pipelines are made.
use super::{lamps, materials::Kind};
use crate::Pass;
use agentengine_core::{Fault, Result};
use agentengine_gpu::wgpu::naga::{Function, Handle, Module};
use std::collections::HashSet;

pub fn check(kind: &Kind) -> Result<()> {
    let (needed, fix) = match kind.state.pass {
        Pass::Opaque | Pass::Transparent | Pass::Sky => (
            "light_to_scene",
            "End `fs` with lit(), soft_lit(), unlit() or surface_exit(), or give the light of the pixel to \
             light_to_scene(). Tone.md in crates/render has an example. Without a tone the shader works as it is",
        ),
        Pass::Post => (
            "tone_curve",
            "Read the picture with scene_color(), which has the curve, or give the light of the target to \
             tone_curve(). Tone.md in crates/render tells more. Without a tone the shader works as it is",
        ),
        _ => return Ok(()),
    };
    let has = |entry: &str| kind.module.entry_points.iter().any(|e| e.name == entry);
    // With its own way back, what the small picture holds is its own affair.
    let small = kind.state.half && has("fs_half") && !has("fs_over");
    let entries = ["fs", "fs_held", "fs_over"].into_iter().chain(small.then_some("fs_half"));
    for entry in entries.filter(|entry| has(entry)) {
        if !reaches(&kind.module, entry, needed) {
            let cause = format!("The shader {} ends in a color, and a view with a tone needs light", kind.name);
            return Err(Fault::new(cause).at(format!("{}.wgsl", kind.name), 0).fix(fix));
        }
    }
    Ok(())
}

/// Whether an entry point calls a function, also through others.
fn reaches(module: &Module, entry: &str, name: &str) -> bool {
    fn search(module: &Module, function: &Function, name: &str, known: &mut HashSet<Handle<Function>>) -> bool {
        let mut called = vec![];
        lamps::calls(&function.body, &mut called);
        called.into_iter().any(|f| {
            let next = &module.functions[f];
            known.insert(f) && (next.name.as_deref() == Some(name) || search(module, next, name, known))
        })
    }
    let mut known = HashSet::new();
    module.entry_points.iter().any(|e| e.name == entry && search(module, &e.function, name, &mut known))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_shaders_of_the_engine_can_draw_into_both_ranges() -> Result<()> {
        let gpu = agentengine_gpu::Gpu::headless()?;
        let folder = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../gpu/shaders"));
        let mut checked = 0;
        for file in std::fs::read_dir(folder)?.flatten().map(|entry| entry.path()) {
            let source = std::fs::read_to_string(&file).unwrap_or_default();
            if ["opaque", "transparent", "sky", "post"].iter().any(|p| source.starts_with(&format!("//! pass={p}"))) {
                let name = file.file_stem().unwrap_or_default().to_string_lossy();
                check(&Kind::new(&gpu, folder, &name, None)?)?;
                checked += 1;
            }
        }
        assert!(checked > 25, "{checked}");
        Ok(())
    }
}
