//! A shader without what its pipelines leave out.
//!
//! A surface shader has all in it that a scene can ask for, such as air and probes, behind `override` constants. For each
//! stage of each pipeline wgpu copies, checks and writes the whole module before it knows what is off. So a constant that is
//! the same in all pipelines of a module gets its value here, once.
use std::collections::{HashMap, HashSet};
use wgpu::naga::{
    Arena, BinaryOperator as Op, Block, Constant, Expression as E, Handle, Literal, Module, Override, Scalar, Span,
    Statement as S, TypeInner, UnaryOperator, compact,
};

struct Known<'a> {
    overrides: HashMap<Handle<Override>, f64>,
    constants: &'a Arena<Constant>,
    globals: &'a Arena<E>,
}
impl Known<'_> {
    /// Of a bool or a whole number that is known before the shader runs. A condition of another kind than these stays.
    fn value(&self, all: &Arena<E>, e: Handle<E>) -> Option<f64> {
        Some(match all[e] {
            E::Literal(Literal::Bool(x)) => x.into(),
            E::Literal(Literal::U32(x)) => x.into(),
            E::Literal(Literal::I32(x)) => x.into(),
            E::Constant(c) => self.value(self.globals, self.constants[c].init)?,
            E::Override(o) => *self.overrides.get(&o)?,
            E::Unary { op: UnaryOperator::LogicalNot, expr } => f64::from(self.value(all, expr)? == 0.),
            E::Binary { op, left, right } => {
                let (a, b) = (self.value(all, left)?, self.value(all, right)?);
                f64::from(match op {
                    Op::Equal => a == b,
                    Op::NotEqual => a != b,
                    Op::Less => a < b,
                    Op::LessEqual => a <= b,
                    Op::Greater => a > b,
                    Op::GreaterEqual => a >= b,
                    _ => return None,
                })
            }
            _ => return None,
        })
    }
    /// Leave out the branches that nobody takes and what follows a `return`. `gone` gets the results of all that.
    fn settle(&self, all: &Arena<E>, block: &mut Block, gone: &mut HashSet<Handle<E>>) {
        let mut out = Block::with_capacity(block.len());
        for (mut statement, span) in std::mem::take(block).span_into_iter() {
            if matches!(out.last(), Some(S::Return { .. } | S::Kill | S::Break | S::Continue)) {
                results(&statement, gone);
                continue;
            }
            match &mut statement {
                S::If { condition, accept, reject } => {
                    if let Some(value) = self.value(all, *condition) {
                        let (taken, other) = if value != 0. { (accept, reject) } else { (reject, accept) };
                        other.iter().for_each(|statement| results(statement, gone));
                        self.settle(all, taken, gone);
                        out.append(taken);
                        continue;
                    }
                    self.settle(all, accept, gone);
                    self.settle(all, reject, gone);
                }
                S::Block(inside) => self.settle(all, inside, gone),
                S::Switch { cases, .. } => cases.iter_mut().for_each(|case| self.settle(all, &mut case.body, gone)),
                S::Loop { body, continuing, .. } => {
                    self.settle(all, body, gone);
                    self.settle(all, continuing, gone);
                }
                _ => {}
            }
            out.push(statement, span);
        }
        *block = out;
    }
}
/// The expressions that get their value in a statement.
fn results(statement: &S, out: &mut HashSet<Handle<E>>) {
    let mut inside = |block: &Block| block.iter().for_each(|statement| results(statement, out));
    match statement {
        S::Block(block) => inside(block),
        S::If { accept, reject, .. } => [accept, reject].into_iter().for_each(inside),
        S::Switch { cases, .. } => cases.iter().for_each(|case| inside(&case.body)),
        S::Loop { body, continuing, .. } => [body, continuing].into_iter().for_each(inside),
        S::Emit(range) => out.extend(range.clone()),
        S::Call { result, .. } | S::Atomic { result, .. } => out.extend(*result),
        S::WorkGroupUniformLoad { result, .. } => out.extend([*result]),
        _ => {}
    }
}

/// A module for pipelines that give these constants. The branches that none of them takes are gone, with all that only
/// those need. The pipelines name their constants as before. `whole` has to be valid, and then this is valid too.
pub fn settled<N: AsRef<str>>(whole: &Module, pipelines: &[&[(N, f64)]]) -> Module {
    let mut known =
        Known { overrides: HashMap::new(), constants: &whole.constants, globals: &whole.global_expressions };
    for (handle, constant) in whole.overrides.iter() {
        let is_bool = match whole.types[constant.ty].inner {
            TypeInner::Scalar(Scalar::BOOL) => true,
            TypeInner::Scalar(Scalar::U32 | Scalar::I32) => false,
            _ => continue,
        };
        // One with a number is named by that.
        let (Some(name), None) = (&constant.name, constant.id) else { continue };
        let default = constant.init.and_then(|init| known.value(known.globals, init));
        // As wgpu makes a bool and a whole number of what it gets.
        let read = |value: f64| if is_bool { f64::from(value != 0.) } else { value.trunc() };
        let mut values = pipelines.iter().map(|given| {
            let given = given.iter().find(|(own, _)| own.as_ref() == name);
            given.map(|(_, value)| read(*value)).or(default)
        });
        if let Some(Some(first)) = values.next()
            && values.all(|value| value == Some(first))
        {
            known.overrides.insert(handle, first);
        }
    }
    let mut module = whole.clone();
    let entries = module.entry_points.iter_mut().map(|entry| &mut entry.function);
    for function in module.functions.iter_mut().map(|(_, function)| function).chain(entries) {
        let mut gone = HashSet::new();
        known.settle(&function.expressions, &mut function.body, &mut gone);
        // What has a name counts as used.
        function.named_expressions.retain(|e, _| !gone.contains(e));
    }
    compact::compact(&mut module, compact::KeepUnused::No);
    for (_, constant) in whole.overrides.iter() {
        if module.overrides.iter().all(|(_, left)| left.name != constant.name) {
            let ty = module.types.insert(whole.types[constant.ty].clone(), Span::UNDEFINED);
            module.overrides.append(Override { ty, init: None, ..constant.clone() }, Span::UNDEFINED);
        }
    }
    module
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Gpu, LIBRARY, library, reflect, wgpu::*};
    use agentengine_core::Result;

    fn names(module: &Module) -> [Vec<&str>; 2] {
        naga::valid::Validator::new(Default::default(), naga::valid::Capabilities::all())
            .validate(module)
            .expect("what is left is valid");
        let functions = module.functions.iter().filter_map(|(_, function)| function.name.as_deref());
        let variables = module.global_variables.iter().filter_map(|(_, variable)| variable.name.as_deref());
        [functions.collect(), variables.collect()]
    }

    const SHADER: &str = "
        override FOG: bool = false;
        override MODE: u32 = 0;
        @group(0) @binding(0) var<storage, read_write> out: vec4f;
        @group(0) @binding(1) var<uniform> far: vec4f;
        @group(0) @binding(2) var<uniform> deep: vec4f;
        fn fog() -> vec4f { return far; }
        fn dive() -> vec4f { return deep; }
        @compute @workgroup_size(1) fn main() {
            if FOG { let more = fog(); out += more; }
            for (var i = 0; i < 2; i++) { if MODE >= 2u { out += dive(); } else { out += 1.; } }
            if !FOG { return; }
            let late = fog();
            out *= late;
        }";
    #[test]
    fn only_what_a_pipeline_can_reach_is_left() -> Result<()> {
        let gpu = Gpu::headless()?;
        let whole = naga::front::wgsl::parse_str(SHADER).expect("valid");
        let (fog, deep): (&[_], &[_]) = (&[("FOG", 1.)], &[("FOG", 1.), ("MODE", 2.)]);
        for (pipelines, functions, variables, open) in [
            (&[&[][..]][..], &[][..], &["out"][..], &[][..]),
            (&[fog], &["fog"], &["out", "far"], &[]),
            (&[deep, deep], &["fog", "dive"], &["out", "far", "deep"], &[]),
            (&[fog, deep], &["fog", "dive"], &["out", "far", "deep"], &["MODE"]),
            (&[&[], deep], &["fog", "dive"], &["out", "far", "deep"], &["FOG", "MODE"]),
        ] {
            let left = settled(&whole, pipelines);
            assert_eq!(names(&left), [functions, variables], "{pipelines:?}");
            // One that is settled has no default any more.
            let of = left.overrides.iter().filter(|(_, constant)| constant.init.is_some());
            assert_eq!(Vec::from_iter(of.filter_map(|(_, constant)| constant.name.as_deref())), open, "{pipelines:?}");
            let module = gpu.module("settled", left);
            // A constant may be named, whether it is settled or not.
            for constants in pipelines.iter().copied() {
                let _ = gpu.device.create_compute_pipeline(&ComputePipelineDescriptor {
                    label: None,
                    layout: None,
                    module: &module,
                    entry_point: Some("main"),
                    compilation_options: PipelineCompilationOptions { constants, ..Default::default() },
                    cache: None,
                });
            }
            gpu.check()?;
        }
        Ok(())
    }
    /// So a game pays nothing for what it does not use. A new part of all surfaces needs an `if` with its constant alone,
    /// and a line here.
    #[test]
    fn a_shader_of_the_engine_has_nothing_that_is_off() -> Result<()> {
        let parts =
            [("AIR", "air"), ("PROBES", "probes"), ("SMOKE", "smoke"), ("SMOKE", "smoke_map"), ("SCENE_LIGHT", "tone")];
        // `air.wgsl` is what makes the air.
        for (shader, _) in LIBRARY.iter().filter(|(name, _)| !name.contains('/') && *name != "air.wgsl") {
            let whole = reflect(shader)?.module;
            let left = settled::<&str>(&whole, &[&[]]);
            let [functions, _] = names(&left);
            for (constant, part) in parts {
                let text = library(&format!("include/{part}.wgsl")).expect("in the library");
                let has = |name: &&&str| text.contains(&format!("fn {name}("));
                if whole.overrides.iter().any(|(_, o)| o.name.as_deref() == Some(constant)) {
                    assert_eq!(functions.iter().find(has), None, "{shader} without {constant}");
                }
            }
        }
        Ok(())
    }
}
