// A full screen effect that reads the finished 3D scene.
#include "frame.wgsl"

const MATERIAL: u32 = 0u;
override PRESERVE_ALPHA: bool = false;

var<private> UV: vec2f;
var<private> SCREEN_UV: vec2f;
var<private> FRAGCOORD: vec4f;
var<private> COLOR: vec4f;

@vertex
fn vs(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    return vec4f(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) at: vec4f) -> @location(0) vec4f {
    FRAGCOORD = at;
    SCREEN_UV = at.xy * frame.pixel;
    UV = SCREEN_UV;
    fragment();
    if PRESERVE_ALPHA { COLOR.a = textureLoad(scene_color_texture, vec2i(at.xy), 0).a; }
    return COLOR;
}
