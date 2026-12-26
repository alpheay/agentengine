//! pass=screen
// A lens that is sharp at one distance, for a scene with one sample in a pixel.
#include "include/focus.wgsl"

@group(0) @binding(2) var depths: texture_depth_2d;

fn samples() -> u32 {
    return 1u;
}
fn depth_at(at: vec2i, i: u32) -> f32 {
    return textureLoad(depths, at, 0);
}
