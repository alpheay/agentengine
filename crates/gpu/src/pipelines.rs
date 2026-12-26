use super::*;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[derive(Default)]
struct Shader {
    seen: std::collections::BTreeSet<PathBuf>,
    text: String,
    files: Vec<PathBuf>,
    /// Where each line of the text comes from: the place in `files` and the number there.
    lines: Vec<(u32, u32)>,
}
impl Shader {
    fn expand(&mut self, path: &Path, stack: &mut Vec<PathBuf>) -> Result<()> {
        let error = |cause: String| {
            Fault::new(cause).at(path.display().to_string(), 0).fix("Check the WGSL file and its includes")
        };
        let (name, source) = open(path).map_err(|e| error(e.to_string()))?;
        if stack.contains(&name) || stack.len() >= 64 {
            return Err(error("Cyclic or excessively deep include".into()));
        }
        if !self.seen.insert(name.clone()) {
            return Ok(());
        }
        let file = self.files.len() as u32;
        self.files.push(name.clone());
        stack.push(name);
        self.text.reserve(source.len());
        for (i, line) in source.lines().enumerate() {
            if let Some(include) = line.trim().strip_prefix("#include \"").and_then(|s| s.strip_suffix('"')) {
                // Relative to where the file was asked for, so a shader of the engine sees the includes
                // that the application puts in its place.
                self.expand(&path.with_file_name(include), stack)?;
            } else {
                self.lines.push((file, i as u32 + 1));
                self.text.push_str(line);
                self.text.push('\n');
            }
        }
        stack.pop();
        Ok(())
    }
}

macro_rules! library {
    ($($name:literal),+ $(,)?) => {
        /// The shaders of the engine, by their path in the shader folder of an application.
        pub(crate) const LIBRARY: &[(&str, &str)] = &[$(($name, include_str!(concat!("../shaders/", $name)))),+];
    };
}
library![
    "include/air.wgsl",
    "include/around.wgsl",
    "include/bloom.wgsl",
    "include/canvas.wgsl",
    "include/early.wgsl",
    "include/exit.wgsl",
    "include/floating_origin.wgsl",
    "include/focus.wgsl",
    "include/frame.wgsl",
    "include/land.wgsl",
    "include/lighting.wgsl",
    "include/model.wgsl",
    "include/noise.wgsl",
    "include/probes.wgsl",
    "include/range.wgsl",
    "include/reach.wgsl",
    "include/rich.wgsl",
    "include/seen.wgsl",
    "include/shine.wgsl",
    "include/sky.wgsl",
    "include/smoke.wgsl",
    "include/smoke_map.wgsl",
    "include/soft.wgsl",
    "include/spatial.wgsl",
    "include/std.wgsl",
    "include/tone.wgsl",
    "include/trail.wgsl",
    "air.wgsl",
    "bloom.wgsl",
    "blur.wgsl",
    "contact.wgsl",
    "copy_depth.wgsl",
    "decal.wgsl",
    "empty_sky.wgsl",
    "focus.wgsl",
    "focus_single.wgsl",
    "foliage.wgsl",
    "grade.wgsl",
    "gradient_sky.wgsl",
    "grass.wgsl",
    "halo.wgsl",
    "model.wgsl",
    "model_blend.wgsl",
    "model_cut.wgsl",
    "model_double.wgsl",
    "occlusion.wgsl",
    "picture_sky.wgsl",
    "probes.wgsl",
    "reflection.wgsl",
    "rich.wgsl",
    "rich_cut.wgsl",
    "rich_cut_sway.wgsl",
    "rich_sway.wgsl",
    "shadow.wgsl",
    "smooth.wgsl",
    "soft.wgsl",
    "soft_glass.wgsl",
    "soft_model.wgsl",
    "soft_model_blend.wgsl",
    "soft_model_cut.wgsl",
    "soft_model_double.wgsl",
    "standard.wgsl",
    "standard_glass.wgsl",
    "standard_unshaded.wgsl",
    "stars.wgsl",
    "studio.wgsl",
    "terrain.wgsl",
    "tinted.wgsl",
    "trail.wgsl",
    "trail_glow.wgsl",
    "upsample.wgsl",
    "veil.wgsl",
    "water.wgsl",
];
/// A shader of the engine such as `include/frame.wgsl`. Every shader folder has them all, without a copy.
/// A file of the same name in the folder takes the place of the engine's.
pub fn library(name: &str) -> Option<&'static str> {
    LIBRARY.iter().find(|(own, _)| *own == name).map(|(_, source)| *source)
}
/// The folder of a crate of the engine, if this computer has its sources, to read a shader again after an edit. `file`
/// is the `file!()` of the caller. A folder that is compiled in could be that of another game: one whose engine is a
/// submodule starts with what the last one has built.
pub fn crate_folder(file: &str) -> Option<PathBuf> {
    if cfg!(feature = "packaged") {
        return None;
    }
    let folder = Path::new(file).ancestors().find(|folder| folder.ends_with("src"))?.parent()?;
    // Cargo names a file of the workspace from there, where the program and its working folder are too.
    let places = [std::env::current_exe(), std::env::current_dir()].into_iter().flatten();
    let places: Vec<PathBuf> =
        places.flat_map(|place| place.ancestors().map(Path::to_owned).collect::<Vec<_>>()).collect();
    places.into_iter().map(|place| place.join(folder)).find(|folder| folder.join("Cargo.toml").is_file())
}
/// The real path and the text of a shader.
fn open(path: &Path) -> std::io::Result<(PathBuf, String)> {
    let missing = match path.canonicalize() {
        Ok(real) => return fs::read_to_string(&real).map(|text| (real, text)),
        Err(missing) => missing,
    };
    let Some((name, source)) = LIBRARY.iter().find(|(name, _)| path.ends_with(name)) else { return Err(missing) };
    // Next to its sources the engine reads the file, so that an edit shows on a reload.
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    let own = FOLDER.get_or_init(|| crate_folder(file!())).as_ref().map(|folder| folder.join("shaders").join(name));
    if let Some(own) = own
        && let Ok(text) = fs::read_to_string(&own)
    {
        return Ok((own, text));
    }
    Ok((Path::new("agentengine").join(name), (*source).into()))
}
pub fn compose(path: impl AsRef<Path>) -> Result<String> {
    Ok(reflect(path)?.source)
}
/// Keep the validated module for parameter checks and bind group reflection.
pub struct Reflected {
    pub source: String,
    pub module: naga::Module,
    pub info: naga::valid::ModuleInfo,
}
pub fn reflect(path: impl AsRef<Path>) -> Result<Reflected> {
    validate(expand(path.as_ref())?, path.as_ref())
}
/// The text of a shader with its includes, as `reflect` gives it, but nothing has checked it.
pub fn unchecked(path: impl AsRef<Path>) -> Result<String> {
    Ok(expand(path.as_ref())?.text)
}
fn expand(path: &Path) -> Result<Shader> {
    let mut shader = Shader::default();
    shader.expand(path, &mut Vec::new())?;
    Ok(shader)
}
fn validate(shader: Shader, path: &Path) -> Result<Reflected> {
    let message = |location: Option<naga::SourceLocation>, cause: String| {
        let n = location.map_or(1, |l| l.line_number);
        let known = shader.lines.get(n.saturating_sub(1) as usize);
        let (file, line) = known.map_or((path, n), |&(file, line)| (&shader.files[file as usize], line));
        Fault::new(cause).at(file.display().to_string(), line).fix("Correct the WGSL at the reported location")
    };
    let module = naga::front::wgsl::parse_str(&shader.text)
        .map_err(|e| message(e.location(&shader.text), e.emit_to_string(&shader.text)))?;
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .map_err(|e| message(e.location(&shader.text), e.emit_to_string(&shader.text)))?;
    let entries = module.entry_points.iter().enumerate().map(|(i, e)| (&e.function, info.get_entry_point(i)));
    for (function, info) in module.functions.iter().map(|(h, f)| (f, &info[h])).chain(entries) {
        if let Some(span) = indexed_write(&function.body, function, info, &module) {
            return Err(message(
                Some(span.location(&shader.text)),
                "Direct3D cannot write to a component or column chosen by a variable. Use select() instead".into(),
            ));
        }
    }
    Ok(Reflected { source: shader.text, module, info })
}
impl Gpu {
    /// A module from what `reflect` has read. A text would be parsed a second time.
    pub fn module(&self, label: &str, read: naga::Module) -> ShaderModule {
        let source = ShaderSource::Naga(std::borrow::Cow::Owned(read));
        self.device.create_shader_module(ShaderModuleDescriptor { label: Some(label), source })
    }
}
/// The first store to `vector[i]` or `matrix[i]` with an index that is not constant. Metal accepts it,
/// the compiler of Direct3D 12 does not.
fn indexed_write(
    block: &naga::Block,
    function: &naga::Function,
    info: &naga::valid::FunctionInfo,
    module: &naga::Module,
) -> Option<naga::Span> {
    use naga::{Expression, Statement as S, TypeInner};
    let inside = |b| indexed_write(b, function, info, module);
    block.span_iter().find_map(|(statement, span)| match statement {
        S::Store { pointer, .. } => {
            let chosen = matches!(function.expressions[*pointer], Expression::Access { .. });
            let part = matches!(info[*pointer].ty.inner_with(&module.types), TypeInner::ValuePointer { space, .. }
                if !matches!(space, naga::AddressSpace::Storage { .. }));
            (chosen && part).then_some(*span)
        }
        S::Block(b) => inside(b),
        S::If { accept, reject, .. } => inside(accept).or_else(|| inside(reject)),
        S::Loop { body, continuing, .. } => inside(body).or_else(|| inside(continuing)),
        S::Switch { cases, .. } => cases.iter().find_map(|c| inside(&c.body)),
        _ => None,
    })
}

pub enum Pipeline {
    Compute(ComputePipeline),
    Render(RenderPipeline),
}
type Build = dyn Fn(&Device, &ShaderModule, Option<&[Entry]>, Option<&PipelineCache>) -> Pipeline + Send + Sync;
struct Recipe {
    name: String,
    path: PathBuf,
    prepared: Option<ShaderModule>,
    embedded: Option<&'static str>,
    ready: Option<Vec<Entry>>,
    build: Box<Build>,
}
impl Recipe {
    fn reads_like(&self, other: &Self) -> bool {
        self.path == other.path && self.embedded == other.embedded && self.prepared == other.prepared
    }
    /// The initial load uses the source or the module that was declared, a later one the file.
    fn module(&self, gpu: &Gpu, first: bool) -> Result<ShaderModule> {
        let read = match (first, &self.prepared, self.embedded) {
            (true, Some(shader), _) => return Ok(shader.clone()),
            (true, None, Some(text)) => validate(Shader { text: text.into(), ..Default::default() }, &self.path)?,
            _ => reflect(&self.path)?,
        };
        Ok(gpu.module(&self.name, read.module))
    }
    /// `module` is the place for that of all recipes with this shader. The first one fills it.
    fn make(
        &self,
        gpu: &Gpu,
        first: bool,
        module: &OnceLock<Result<ShaderModule>>,
        entries: Option<&[Entry]>,
    ) -> Result<Pipeline> {
        let internal = gpu.device.push_error_scope(ErrorFilter::Internal);
        let scope = gpu.device.push_error_scope(ErrorFilter::Validation);
        let shader = module.get_or_init(|| self.module(gpu, first)).clone()?;
        gpu.count_pipeline();
        let pipeline = (self.build)(&gpu.device, &shader, entries, None);
        match block_on(scope.pop()).or(block_on(internal.pop())) {
            Some(e) => {
                // The error only says that a shader was refused, the reason is kept with the module.
                let reasons = block_on(shader.get_compilation_info()).messages;
                let cause = reasons.into_iter().next().map_or_else(|| e.to_string(), |r| format!("{e}\n{}", r.message));
                Err(fault(cause).at(self.path.display().to_string(), 0))
            }
            None => Ok(pipeline),
        }
    }
}
#[derive(Default)]
pub struct Pipelines {
    recipes: Vec<Recipe>,
    loaded: Option<Vec<Pipeline>>,
}
impl Pipelines {
    /// Use a self-contained source at load. Only explicit reloads read the file.
    pub fn declare_embedded(
        &mut self,
        name: &str,
        path: impl Into<PathBuf>,
        source: &'static str,
        build: impl Fn(&Device, &ShaderModule, Option<&PipelineCache>) -> Pipeline + Send + Sync + 'static,
    ) -> Result<()> {
        self.declare(name, path, build)?;
        self.recipes.last_mut().expect("just declared").embedded = Some(source);
        Ok(())
    }
    /// A previously validated module for the initial load. A reload reads
    /// the file again, so edits still replace all variants atomically.
    pub fn declare_prepared(
        &mut self,
        name: &str,
        path: impl Into<PathBuf>,
        shader: &ShaderModule,
        build: impl Fn(&Device, &ShaderModule, Option<&PipelineCache>) -> Pipeline + Send + Sync + 'static,
    ) -> Result<()> {
        self.declare(name, path, build)?;
        self.recipes.last_mut().expect("just declared").prepared = Some(shader.clone());
        Ok(())
    }
    /// The same with entries from `Gpu::bundle`, or without. If they fail, the module is used.
    pub fn declare_bundled(
        &mut self,
        name: &str,
        path: impl Into<PathBuf>,
        shader: &ShaderModule,
        ready: Option<Vec<Entry>>,
        build: impl Fn(&Device, &ShaderModule, Option<&[Entry]>, Option<&PipelineCache>) -> Pipeline + Send + Sync + 'static,
    ) -> Result<()> {
        self.declare(name, path, |_, _, _| unreachable!())?;
        let recipe = self.recipes.last_mut().expect("just declared");
        (recipe.prepared, recipe.ready, recipe.build) = (Some(shader.clone()), ready, Box::new(build));
        Ok(())
    }
    pub fn declare(
        &mut self,
        name: &str,
        path: impl Into<PathBuf>,
        build: impl Fn(&Device, &ShaderModule, Option<&PipelineCache>) -> Pipeline + Send + Sync + 'static,
    ) -> Result<()> {
        if self.loaded.is_some() || self.recipes.iter().any(|r| r.name == name) {
            return Err(Fault::new(format!("Late or duplicate pipeline: {name}")).fix("Declare once before loading"));
        }
        self.recipes.push(Recipe {
            name: name.into(),
            path: path.into(),
            embedded: None,
            prepared: None,
            ready: None,
            build: Box::new(move |device, module, _, cache| build(device, module, cache)),
        });
        Ok(())
    }
    pub fn load(&mut self, gpu: &Gpu) -> Result<()> {
        if self.loaded.is_some() {
            return Err(Fault::new("Pipelines already loaded"));
        }
        self.reload(gpu)
    }
    /// Atomic replacement. A failed edit leaves every old pipeline usable.
    pub fn reload(&mut self, gpu: &Gpu) -> Result<()> {
        gpu.poll()?;
        let first = self.loaded.is_none();
        let modules: Vec<_> = self.recipes.iter().map(|_| OnceLock::new()).collect();
        let ready = agentengine_core::jobs::map(&self.recipes, |recipe| {
            let module = &modules[self.recipes.iter().position(|r| r.reads_like(recipe)).expect("it is one of them")];
            let entries = recipe.ready.as_deref().filter(|_| first);
            match (recipe.make(gpu, first, module, entries), entries) {
                (Err(e), Some(entries)) if !gpu.failed() => {
                    eprintln!("{} is compiled alone: {e}", recipe.name);
                    gpu.forget(entries);
                    recipe.make(gpu, first, module, None)
                }
                (made, _) => made,
            }
        });
        // A lost device or exhausted memory is the reason for every other fault.
        gpu.check()?;
        let mut faults: Vec<_> = ready.iter().filter_map(|r| r.as_ref().err().map(Fault::to_string)).collect();
        faults.dedup();
        let ready = ready.into_iter().collect::<Result<Vec<_>>>().map_err(|mut first| {
            // Another driver may refuse several shaders. Show them all, not one for each start.
            for other in faults.iter().skip(1) {
                first.cause.push_str("\n\nAlso ");
                first.cause.push_str(other);
            }
            first
        })?;
        self.loaded = Some(ready);
        Ok(())
    }
    pub fn get(&self, name: &str) -> Result<&Pipeline> {
        self.recipes.iter().position(|r| r.name == name).and_then(|i| self.loaded.as_ref()?.get(i)).ok_or_else(|| {
            Fault::new(format!("Unloaded pipeline: {name}"))
                .fix("Declare it under this name, then load all pipelines before the first picture.")
        })
    }
}
