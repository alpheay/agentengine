use crate::{Params, Texture, TextureKind, Uniform};
use agentengine_core::{Fault, Result};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use wgpu::naga::{self, ArraySize, ImageClass, ImageDimension, ScalarKind, TypeInner as Ty};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    Opaque,
    Transparent,
    Sky,
    Shadow,
    Screen,
    Post,
    Compute,
    Canvas,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blend {
    None,
    Mix,
    Add,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cull {
    Back,
    Front,
    None,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    Write,
    Read,
    None,
    Prepass,
}
#[derive(Debug, Clone)]
pub struct ShaderState {
    pub pass: Pass,
    pub blend: Blend,
    pub cull: Cull,
    pub depth: Depth,
    pub reads_scene: bool,
    pub half: bool,
    pub early: bool,
    pub own_shadow: bool,
    /// It casts none, and is in no picture of the depth alone: its vertices are not where the mesh has them.
    pub no_shadow: bool,
    pub black: Vec<String>,
    pub skip_vertex_transform: bool,
    pub unshaded: bool,
    pub fog: bool,
    pub shadows: bool,
    pub diffuse: Diffuse,
    pub specular: bool,
    pub variants: Vec<Variant>,
    pub defines: BTreeMap<String, Vec<String>>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Diffuse {
    Burley,
    Lambert,
    Wrap,
}
impl ShaderState {
    pub fn parse(source: &str) -> Result<Self> {
        let err = |word: &str| {
            Fault::new(format!("Invalid shader directive {word}"))
                .at("", 1)
                .fix("Check the first line against agentengine-render's README")
        };
        let mut words = source
            .lines()
            .next()
            .and_then(|s| s.strip_prefix("//! pass="))
            .ok_or_else(|| err("pass"))?
            .split_ascii_whitespace();
        let pass = match words.next() {
            Some("opaque") => Pass::Opaque,
            Some("transparent") => Pass::Transparent,
            Some("sky") => Pass::Sky,
            Some("shadow") => Pass::Shadow,
            Some("screen") => Pass::Screen,
            Some("post") => Pass::Post,
            Some("compute") => Pass::Compute,
            Some("canvas") => Pass::Canvas,
            _ => return Err(err("pass")),
        };
        let transparent = pass == Pass::Transparent;
        let mut s = Self {
            pass,
            blend: if transparent { Blend::Mix } else { Blend::None },
            cull: if matches!(pass, Pass::Opaque | Pass::Transparent) { Cull::Back } else { Cull::None },
            depth: if transparent { Depth::Read } else { Depth::Write },
            reads_scene: false,
            half: false,
            early: false,
            own_shadow: false,
            no_shadow: false,
            black: vec![],
            skip_vertex_transform: false,
            unshaded: false,
            fog: true,
            shadows: true,
            diffuse: Diffuse::Burley,
            specular: true,
            variants: vec![],
            defines: BTreeMap::new(),
        };
        let mut keys = BTreeSet::new();
        for word in words {
            let (key, v) = word.split_once('=').ok_or_else(|| err(word))?;
            if !keys.insert(key) {
                return Err(err(word));
            }
            match (key, v) {
                ("blend", "none") => s.blend = Blend::None,
                ("blend", "mix") => s.blend = Blend::Mix,
                ("blend", "add") => s.blend = Blend::Add,
                ("cull", "back") => s.cull = Cull::Back,
                ("cull", "front") => s.cull = Cull::Front,
                ("cull", "none") => s.cull = Cull::None,
                ("depth", "write") => s.depth = Depth::Write,
                ("depth", "read") => s.depth = Depth::Read,
                ("depth", "none") => s.depth = Depth::None,
                ("depth", "prepass") => s.depth = Depth::Prepass,
                ("reads", "scene") => s.reads_scene = true,
                ("size", "half") => s.half = true,
                ("early", "half") => s.early = true,
                ("shadow", "own") => s.own_shadow = true,
                ("shadow", "none") => s.no_shadow = true,
                ("shadow", "shared") => s.own_shadow = false,
                ("black", names) if names.split(',').all(|n| !n.is_empty()) => {
                    s.black = names.split(',').map(str::to_owned).collect()
                }
                ("vertex", "skip") => s.skip_vertex_transform = true,
                ("lighting", "unshaded") => s.unshaded = true,
                ("fog", "off") => s.fog = false,
                ("shadows", "off") => s.shadows = false,
                ("diffuse", "burley") => s.diffuse = Diffuse::Burley,
                ("diffuse", "lambert") => s.diffuse = Diffuse::Lambert,
                ("diffuse", "lambert_wrap") => s.diffuse = Diffuse::Wrap,
                ("specular", "off") => s.specular = false,
                ("specular", "schlick_ggx") => s.specular = true,
                _ => return Err(err(word)),
            }
        }
        for (index, line) in source.lines().enumerate().skip(1).take_while(|(_, line)| line.starts_with("//!")) {
            let error = || Fault::new(format!("Invalid shader variant {line}")).at("", index as u32 + 1);
            if let Some(rest) = line.strip_prefix("//! define=") {
                let mut words = rest.split_ascii_whitespace();
                let name = words.next().ok_or_else(error)?;
                let fields = words.map(str::to_owned).collect::<Vec<_>>();
                if fields.is_empty()
                    || s.defines.len() + s.variants.len() >= 3
                    || fields.iter().any(|f| s.defines.values().flatten().any(|v| v == f))
                    || s.variants.iter().any(|v| v.name == name)
                    || s.defines.insert(name.into(), fields).is_some()
                {
                    return Err(error());
                }
                continue;
            }
            let mut words = line.strip_prefix("//! variant=").ok_or_else(error)?.split_ascii_whitespace();
            let name = words.next().ok_or_else(error)?;
            if s.variants.len() + s.defines.len() >= 3
                || s.defines.contains_key(name)
                || s.variants.iter().any(|v| v.name == name)
            {
                return Err(error());
            }
            let mut values = Vec::new();
            let mut seen = BTreeSet::new();
            for word in words {
                let (field, v) = word.split_once('=').ok_or_else(error)?;
                let (key, part) = match field.split_once('.') {
                    None => (field, None),
                    Some((key, part)) if part.len() == 1 => (key, Some("xyzw".find(part).ok_or_else(error)?)),
                    _ => return Err(error()),
                };
                let x = v.parse::<f64>().map_err(|_| error())?;
                if !x.is_finite() || !seen.insert((key, part)) {
                    return Err(error());
                }
                values.push((key.to_owned(), part, x));
            }
            if values.is_empty() {
                return Err(error());
            }
            s.variants.push(Variant { name: name.to_owned(), values })
        }
        Ok(s)
    }
    pub(crate) fn validate(&self, m: &naga::Module) -> Result<()> {
        let fields = m
            .types
            .iter()
            .find_map(|(_, t)| match &t.inner {
                Ty::Struct { members, .. } if t.name.as_deref() == Some("Material") => Some(members.as_slice()),
                _ => None,
            })
            .unwrap_or_default();
        for (name, params) in &self.defines {
            if !m.overrides.iter().any(|(_, o)| {
                o.name.as_ref() == Some(name)
                    && matches!(m.types[o.ty].inner, Ty::Scalar(naga::Scalar::BOOL))
                    && o.init.is_some_and(|i| {
                        matches!(m.global_expressions[i], naga::Expression::Literal(naga::Literal::Bool(false)))
                    })
            }) || params.iter().any(|p| !fields.iter().any(|f| f.name.as_ref() == Some(p)))
            {
                return Err(Fault::new(format!("Invalid shader define {name}")));
            }
        }
        for (i, v) in self.variants.iter().enumerate() {
            let err = |name: &str| {
                Fault::new(format!("Invalid variant {} condition or override {name}", v.name)).at("", i as u32 + 2)
            };
            if !m.overrides.iter().any(|(_, o)| {
                o.name.as_deref() == Some(v.name.as_str())
                    && matches!(m.types[o.ty].inner, Ty::Scalar(naga::Scalar::BOOL))
                    && o.init.is_some_and(|h| {
                        matches!(m.global_expressions[h], naga::Expression::Literal(naga::Literal::Bool(false)))
                    })
            }) {
                return Err(err(&v.name));
            }
            for (name, part, x) in &v.values {
                let field =
                    fields.iter().find(|f| f.name.as_deref() == Some(name.as_str())).ok_or_else(|| err(name))?;
                let scalar = match m.types[field.ty].inner {
                    Ty::Scalar(s) if part.is_none() => s,
                    Ty::Vector { size, scalar } if part.is_some_and(|p| p < size as usize) => scalar,
                    _ => return Err(err(name)),
                };
                let valid = match scalar.kind {
                    ScalarKind::Float => (*x as f32).is_finite(),
                    ScalarKind::Sint => f64::from(*x as i32) == *x,
                    ScalarKind::Uint => f64::from(*x as u32) == *x,
                    _ => false,
                };
                if !valid {
                    return Err(err(name));
                }
            }
        }
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub struct Variant {
    pub name: String,
    pub values: Vec<(String, Option<usize>, f64)>,
}
impl Variant {
    pub fn fits(&self, value: impl Fn(&str, usize) -> Option<f64>) -> bool {
        self.values.iter().all(|(k, c, n)| value(k, c.unwrap_or(0)) == Some(*n))
    }
}
pub struct Shader {
    pub state: ShaderState,
    pub source: String,
    pub module: std::sync::Arc<naga::Module>,
    pub(crate) info: std::sync::Arc<naga::valid::ModuleInfo>,
    pub(crate) path: Option<std::path::PathBuf>,
}
impl Shader {
    pub fn variants(&self) -> &[Variant] {
        &self.state.variants
    }
    pub fn select(&self, value: impl Fn(&str, usize) -> Option<f64>) -> Option<&Variant> {
        self.variants().iter().find(|v| v.fits(&value))
    }
}
/// Parameter information for a batch of independent shader files.
pub struct Declaration {
    name: &'static str,
    fields: fn() -> Vec<(&'static str, Uniform)>,
}
impl Declaration {
    pub fn of<P: Params>() -> Self {
        Self { name: P::SHADER, fields: || P::default().fields() }
    }
}
#[derive(Default)]
pub struct Shaders(BTreeMap<String, Shader>);
impl Shaders {
    pub fn get(&self, name: &str) -> Option<&Shader> {
        self.0.get(name)
    }
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Shader)> {
        self.0.iter().map(|(n, s)| (n.as_str(), s))
    }
    /// Reflect on the worker pool, then check parameters in declaration order.
    pub fn load_many(&mut self, folder: &Path, declarations: &[Declaration]) -> Result<()> {
        let files = agentengine_core::jobs::map(declarations, |decl| {
            let path = folder.join(format!("{}.wgsl", decl.name));
            let shader = agentengine_gpu::reflect(&path);
            (path, shader)
        });
        for (decl, (path, shader)) in declarations.iter().zip(files) {
            self.insert(decl, shader?, Some(path.clone())).map_err(|e| {
                let line = e.line;
                e.at(path.display().to_string(), line)
            })?;
        }
        Ok(())
    }
    pub fn load<P: Params>(&mut self, folder: impl AsRef<Path>) -> Result<&mut Shader> {
        let path = folder.as_ref().join(format!("{}.wgsl", P::SHADER));
        let known = match self.0.get(P::SHADER) {
            Some(shader) => shader.source == agentengine_gpu::unchecked(&path)?,
            None => false,
        };
        let decl = Declaration::of::<P>();
        let shader = if known {
            self.share(&decl)
        } else {
            let reflected = agentengine_gpu::reflect(&path)?;
            self.insert(&decl, reflected, Some(path.clone()))
        };
        shader.map_err(|e| {
            let line = e.line;
            e.at(path.display().to_string(), line)
        })
    }
    pub fn register<P: Params>(&mut self, source: &str) -> Result<&mut Shader> {
        let module = naga::front::wgsl::parse_str(source).map_err(|e| {
            Fault::new(e.emit_to_string(source))
                .at(format!("{}.wgsl", P::SHADER), e.location(source).map_or(1, |l| l.line_number))
        })?;
        let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module)
            .map_err(|e| {
                Fault::new(e.emit_to_string(source))
                    .at(format!("{}.wgsl", P::SHADER), e.location(source).map_or(1, |l| l.line_number))
            })?;
        self.insert(&Declaration::of::<P>(), agentengine_gpu::Reflected { source: source.into(), module, info }, None)
    }
    fn insert(
        &mut self,
        decl: &Declaration,
        reflected: agentengine_gpu::Reflected,
        path: Option<std::path::PathBuf>,
    ) -> Result<&mut Shader> {
        let agentengine_gpu::Reflected { module, info, source } = reflected;
        let name = decl.name;
        if let Some(shader) = self.0.get(name) {
            if shader.source != source {
                return Err(Fault::new(format!("Duplicate shader {name} with different source")));
            }
            return self.share(decl);
        }
        let error = |line, cause| wrong(name, line, cause);
        let state = ShaderState::parse(&source)?;
        state.validate(&module).map_err(|e| error(e.line, e.cause))?;
        check(&module, (decl.fields)(), &state).map_err(|e| error(1, e.cause))?;
        let shader = Shader { state, source, module: module.into(), info: info.into(), path };
        Ok(self.0.entry(name.to_owned()).or_insert(shader))
    }
    /// The shader that is there already. Views can share WGSL while declaring their own parameter types.
    fn share(&mut self, decl: &Declaration) -> Result<&mut Shader> {
        let shader = self.0.get_mut(decl.name).ok_or_else(|| Fault::new(format!("Unknown shader {}", decl.name)))?;
        check(&shader.module, (decl.fields)(), &shader.state).map_err(|e| wrong(decl.name, 1, e.cause))?;
        Ok(shader)
    }
}
fn wrong(name: &str, line: u32, cause: String) -> Fault {
    Fault::new(cause).at(format!("{name}.wgsl"), line).fix("Check WGSL against the parameter declaration")
}
fn matches_type(module: &naga::Module, ty: naga::Handle<naga::Type>, value: &Uniform) -> bool {
    use Uniform as U;
    match (&module.types[ty].inner, value) {
        (Ty::Scalar(s), U::Float(_)) => *s == naga::Scalar::F32,
        (Ty::Scalar(s), U::Unsigned(_)) => *s == naga::Scalar::U32,
        (Ty::Scalar(s), U::Signed(_)) => *s == naga::Scalar::I32,
        (Ty::Vector { size, scalar }, v) if *scalar == naga::Scalar::F32 => {
            matches!((*size as u8, v), (2, U::Vec2(_)) | (3, U::Vec3(_)) | (4, U::Vec4(_)))
        }
        (Ty::Matrix { columns, rows, scalar }, v) if *scalar == naga::Scalar::F32 && columns == rows => {
            matches!((*rows as u8, v), (3, U::Mat3(_)) | (4, U::Mat4(_)))
        }
        (Ty::Array { base, size: ArraySize::Constant(n), .. }, U::Array(a)) => {
            n.get() as usize == a.len() && a.iter().all(|v| matches_type(module, *base, v))
        }
        (
            Ty::Image { dim, arrayed, class: ImageClass::Sampled { kind: ScalarKind::Float, multi: false } },
            U::Texture(t),
        ) => {
            let kind = match (dim, arrayed) {
                (ImageDimension::D2, false) => TextureKind::D2,
                (ImageDimension::D2, true) => TextureKind::Array,
                (ImageDimension::D3, false) => TextureKind::D3,
                (ImageDimension::Cube, false) => TextureKind::Cube,
                _ => return false,
            };
            matches!(t, Texture::White | Texture::Black) || t.kind() == kind
        }
        _ => false,
    }
}
pub(crate) fn check(module: &naga::Module, fields: Vec<(&str, Uniform)>, state: &ShaderState) -> Result<()> {
    let mut fields: BTreeMap<_, _> = fields.into_iter().collect();
    for name in &state.black {
        if !matches!(fields.get(name.as_str()), Some(Uniform::Texture(_))) {
            return Err(Fault::new(format!("Unknown black texture {name}")));
        }
    }
    let mut require = |name: &str, ty| {
        if !fields.contains_key(name) && state.defines.values().flatten().any(|f| f == name) {
            return Ok(());
        }
        let v = fields.remove(name).ok_or_else(|| Fault::new(format!("Missing parameter {name}")))?;
        if !matches_type(module, ty, &v) {
            return Err(Fault::new(format!("Wrong type for {name}")));
        }
        Ok(())
    };
    for (_, global) in module.global_variables.iter() {
        if global.binding.as_ref().is_none_or(|b| b.group != 1) {
            continue;
        }
        match module.types[global.ty].inner {
            Ty::Array { base, size: ArraySize::Dynamic, .. }
                if module.types[base].name.as_deref() == Some("Material") =>
            {
                let Ty::Struct { ref members, .. } = module.types[base].inner else {
                    return Err(Fault::new("Expected struct Material"));
                };
                for member in members {
                    require(member.name.as_deref().unwrap_or_default(), member.ty)?;
                }
            }
            Ty::Image { .. } => require(global.name.as_deref().unwrap_or_default(), global.ty)?,
            Ty::Sampler { .. } => (),
            _ => return Err(Fault::new("Expected a Material array or texture")),
        }
    }
    if let Some(name) = fields.keys().next() {
        return Err(Fault::new(format!("Extra parameter {name}")));
    }
    Ok(())
}
