//! pass=opaque blend=none cull=back depth=write shadow=shared
// One color that no light changes.
#include "include/spatial.wgsl"

struct Material {
    albedo: vec4f,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;

const FOG = true;

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) draw: u32,
    @location(1) view_position: vec3f,
}

@vertex
fn vs(in: VertexIn) -> Varyings {
    load_vertex(in);
    place_vertex();
    var out: Varyings;
    out.clip = clip_position();
    out.draw = DRAW;
    out.view_position = VERTEX;
    return out;
}

@vertex
fn vs_shadow(in: VertexIn) -> @builtin(position) vec4f {
    load_vertex(in);
    place_vertex();
    return shadow_position();
}

@fragment
fn fs(in: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    load_fragment(in.draw, in.clip, in.view_position, front);
    ALBEDO = materials[MATERIAL].albedo.rgb;
    return unlit();
}
