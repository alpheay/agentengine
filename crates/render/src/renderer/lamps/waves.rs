//! Whether a shadow changes although nothing in the scene does.
use agentengine_gpu::wgpu::naga::{self, Block, Expression, Function, Handle, Module, Statement, TypeInner};
use std::collections::HashSet;

/// Whether an entry point for shadow maps reads `frame.time`, directly or in a function it calls.
pub fn reads_time(module: &Module) -> bool {
    let Some((frame, global)) = module.global_variables.iter().find(|(_, g)| g.name.as_deref() == Some("frame")) else {
        return false;
    };
    let TypeInner::Struct { members, .. } = &module.types[global.ty].inner else { return false };
    let Some(time) = members.iter().position(|m| m.name.as_deref() == Some("time")) else { return false };
    let mut known = HashSet::new();
    let entries = module.entry_points.iter().filter(|e| matches!(e.name.as_str(), "vs_shadow" | "vs_cut" | "fs_cut"));
    entries.map(|e| &e.function).any(|f| reads(module, f, frame, time as u32, &mut known))
}
fn reads(
    module: &Module,
    function: &Function,
    frame: Handle<naga::GlobalVariable>,
    time: u32,
    known: &mut HashSet<Handle<Function>>,
) -> bool {
    let all = &function.expressions;
    let own = all.iter().any(|(_, e)| match e {
        Expression::AccessIndex { base, index } => {
            *index == time && matches!(all[*base], Expression::GlobalVariable(g) if g == frame)
        }
        // A copy of the whole struct has the time too.
        Expression::Load { pointer } => matches!(all[*pointer], Expression::GlobalVariable(g) if g == frame),
        _ => false,
    });
    if own {
        return true;
    }
    let mut called = vec![];
    calls(&function.body, &mut called);
    called.into_iter().any(|f| known.insert(f) && reads(module, &module.functions[f], frame, time, known))
}
pub fn calls(block: &Block, out: &mut Vec<Handle<Function>>) {
    for statement in block {
        match statement {
            Statement::Call { function, .. } => out.push(*function),
            Statement::Block(b) => calls(b, out),
            Statement::If { accept, reject, .. } => {
                calls(accept, out);
                calls(reject, out);
            }
            Statement::Switch { cases, .. } => cases.iter().for_each(|c| calls(&c.body, out)),
            Statement::Loop { body, continuing, .. } => {
                calls(body, out);
                calls(continuing, out);
            }
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn moves(body: &str) -> bool {
        let source = format!(
            "struct Frame {{ size: f32, time: f32 }}
            @group(0) @binding(0) var<uniform> frame: Frame;
            fn wind(x: f32) -> f32 {{ return sin(frame.time + x); }}
            fn idle(x: f32) -> f32 {{ return frame.size * x; }}
            @fragment fn fs() -> @location(0) vec4f {{ return vec4f(frame.time); }}
            @vertex fn vs_shadow() -> @builtin(position) vec4f {{ {body} }}"
        );
        reads_time(&naga::front::wgsl::parse_str(&source).unwrap())
    }
    #[test]
    fn only_shadows_that_use_the_time_move() {
        assert!(!moves("return vec4f(idle(1.0));"), "only the picture uses it");
        assert!(moves("return vec4f(frame.time);"));
        assert!(moves("if idle(1.0) > 0.0 { return vec4f(wind(1.0)); } return vec4f(0.0);"));
        assert!(moves("let all = frame; return vec4f(all.time);"));
    }
}
