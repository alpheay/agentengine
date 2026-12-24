//! Makes `assets/mannequin.glb`, the figure that comes with the engine, from nothing but numbers.
//!
//! `cargo run --release -p agentengine-animation --example mannequin`
mod body;
mod file;
mod motion;

fn main() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/mannequin.glb");
    let bytes = make();
    println!("{} bytes", bytes.len());
    let gltf = agentengine_assets::read_gltf("mannequin.glb", &bytes, |_| None).expect("the new file can be read");
    print!("{}", agentengine_animation::describe(&gltf.model));
    std::fs::write(path, bytes).expect("the assets folder can be written");
}

/// The whole file. The same on every computer.
pub fn make() -> Vec<u8> {
    let parts = body::parts();
    // The clips need the skeleton, so it is read back once without them.
    let still = file::write(&parts, &[]);
    let gltf = agentengine_assets::read_gltf("mannequin.glb", &still, |_| None).expect("the new file can be read");
    let clips = motion::clips(&agentengine_animation::Skeleton::of(&gltf.model));
    file::write(&parts, &clips)
}
