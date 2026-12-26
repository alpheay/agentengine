//! pass=screen
// A lens that is sharp at one distance, for a scene with several samples in a pixel.
#include "include/focus.wgsl"

@group(0) @binding(2) var depths: texture_depth_multisampled_2d;

fn samples() -> u32 {
    return textureNumSamples(depths);
}
fn depth_at(at: vec2i, i: u32) -> f32 {
    return textureLoad(depths, at, i);
}
