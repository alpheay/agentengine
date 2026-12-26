//! Whether a shader can draw into a scene that holds light, see `include/range.wgsl` and [`crate::Range`].
//!
//! All of the engine can. One of a game that ends in a color of its own would show there as light, much too dark or much
//! too bright, so it is a fault when its pipelines are made. So is one that takes the light of `lit()` for a color,
//! changes it and encodes it again.
use super::{lamps, materials::Kind};
use crate::Pass;
use agentengine_core::{Fault, Result};
use agentengine_gpu::wgpu::naga::{Block, Expression, Function, Handle, Module, Statement};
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
        // `fs` of a sky is that of the engine, and after the curve there are only colors.
        let surface = matches!(kind.state.pass, Pass::Opaque | Pass::Transparent);
        let function = kind.module.entry_points.iter().find(|e| e.name == entry).map(|e| &e.function);
        if surface && function.is_some_and(|f| encoded(&kind.module, f, &mut HashSet::new())) {
            let cause =
                format!("The shader {} encodes its light by itself, and a view with a tone needs light", kind.name);
            return Err(Fault::new(cause).at(format!("{}.wgsl", kind.name), 0).fix(
                "Take lit_surface(), soft_surface(glow) or unlit_surface() in place of lit(), soft_lit() or unlit(), \
                 change the color of that, which is light, and end `fs` with surface_exit(). Drawing.md in \
                 crates/render tells more. Without a tone the shader works as it is",
            ));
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

/// Whether what a function gives back is sRGB that it has just made, or one that it calls. One that asks for the range
/// knows what it does. Values are followed through its variables, but not into the arguments of a call.
fn encoded(module: &Module, function: &Function, known: &mut HashSet<Handle<Function>>) -> bool {
    let all = &function.expressions;
    let mut asked = all.iter().filter_map(|(_, e)| if let Expression::Override(o) = e { Some(*o) } else { None });
    if asked.any(|o| module.overrides[o].name.as_deref() == Some("SCENE_LIGHT")) {
        return false;
    }
    let variable = |mut pointer: Handle<Expression>| {
        while let Expression::Access { base, .. } | Expression::AccessIndex { base, .. } = all[pointer] {
            pointer = base;
        }
        pointer
    };
    let (mut next, mut stores) = (vec![], vec![]);
    values(&function.body, &mut next, &mut stores);
    let mut seen = HashSet::new();
    while let Some(value) = next.pop() {
        if !seen.insert(value) {
            continue;
        }
        match &all[value] {
            Expression::CallResult(f) => {
                let called = &module.functions[*f];
                let color = matches!(called.name.as_deref(), Some("linear_to_srgb" | "scene_color"));
                if color || known.insert(*f) && encoded(module, called, known) {
                    return true;
                }
            }
            Expression::Load { pointer } => {
                let from = variable(*pointer);
                next.extend(stores.iter().filter(|s| variable(s[0]) == from).map(|s| s[1]));
                if let Expression::LocalVariable(v) = all[from] {
                    next.extend(function.local_variables[v].init);
                }
            }
            Expression::Compose { components, .. } => next.extend(components),
            Expression::Access { base: v, .. }
            | Expression::AccessIndex { base: v, .. }
            | Expression::Splat { value: v, .. }
            | Expression::Swizzle { vector: v, .. }
            | Expression::Unary { expr: v, .. }
            | Expression::As { expr: v, .. } => next.push(*v),
            Expression::Binary { left: a, right: b, .. } | Expression::Select { accept: a, reject: b, .. } => {
                next.extend([*a, *b]);
            }
            Expression::Math { arg, arg1, arg2, arg3, .. } => {
                next.extend([Some(*arg), *arg1, *arg2, *arg3].into_iter().flatten());
            }
            _ => (),
        }
    }
    false
}
/// What a function gives back, and what it writes where. Who gets a pointer can write there too.
pub(super) fn values(block: &Block, back: &mut Vec<Handle<Expression>>, stores: &mut Vec<[Handle<Expression>; 2]>) {
    for statement in block {
        match statement {
            Statement::Return { value } => back.extend(*value),
            Statement::Store { pointer, value } => stores.push([*pointer, *value]),
            Statement::Call { arguments, .. } => stores.extend(arguments.iter().map(|given| [*given; 2])),
            Statement::Block(b) => values(b, back, stores),
            Statement::If { accept: a, reject: b, .. } | Statement::Loop { body: a, continuing: b, .. } => {
                values(a, back, stores);
                values(b, back, stores);
            }
            Statement::Switch { cases, .. } => cases.iter().for_each(|c| values(&c.body, back, stores)),
            _ => (),
        }
    }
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
