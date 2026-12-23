//! Many entry points in few Metal libraries.
//!
//! wgpu makes a library for every stage of every pipeline. Metal first loads the types of
//! textures (25 to 50 ms each) and matrices (20 ms) for each of them, and then compiles the same
//! lighting again: 150 ms of processor time for a shader that adds 20. Here naga writes each entry
//! point as wgpu does it, and one library holds many of them with everything equal only once.
use super::*;
#[cfg(target_os = "macos")]
mod metal;

/// One entry point with the constants and the bind groups of one pipeline.
pub struct Stage<'a> {
    pub module: &'a naga::Module,
    pub info: &'a naga::valid::ModuleInfo,
    pub kind: naga::ShaderStage,
    pub entry: &'a str,
    pub constants: &'a [(String, f64)],
    pub groups: &'a [Vec<BindGroupLayoutEntry>],
}
/// What a pipeline names as its module and entry point. Its constants are applied already.
#[derive(Clone)]
pub struct Entry {
    pub module: ShaderModule,
    pub name: String,
}
/// The entries so far, by the hash of what naga wrote. Later pipelines use many of them again.
pub(crate) type Entries = Mutex<std::collections::HashMap<u128, Entry>>;

impl Gpu {
    /// An entry for each stage, or nothing where wgpu compiles the shaders itself: on Windows,
    /// and on a Mac after a failure, because only that names the file.
    ///
    /// Arrays of fixed length, vectors and textures are clamped as wgpu does it. Compute shaders,
    /// `arrayLength` and names that start with `naga_` are refused: the answer is `None`.
    ///
    /// # Safety
    /// Such a library does not know how long a buffer is. Nothing here can check the rest, so
    /// the caller promises for each stage:
    /// - The module is a shader of this program, not one that was read again from a file, and
    ///   `info` is what the validator said about this module.
    /// - Every index into an array without a fixed length is inside the buffer that is bound.
    /// - `groups` are the entries of the pipeline's layout.
    #[allow(unsafe_code)]
    pub unsafe fn bundle(&self, stages: &[Stage]) -> Option<Vec<Entry>> {
        #[cfg(target_os = "macos")]
        if self.features.contains(Features::PASSTHROUGH_SHADERS) {
            let ready = metal::bundle(&self.device, &self.entries, stages);
            return ready.inspect_err(|e| eprintln!("The shaders are compiled one by one: {e}")).ok();
        }
        let _ = stages;
        None
    }
    /// Later bundles make these entries again.
    pub(crate) fn forget(&self, failed: &[Entry]) {
        let mut entries = self.entries.lock().expect("entry lock");
        entries.retain(|_, e| failed.iter().all(|f| f.name != e.name));
    }
}
