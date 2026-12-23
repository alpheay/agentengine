//! pass=transparent blend=mix cull=back depth=read
// The parts of Godot's StandardMaterial3D that clear glass needs.
#include "include/spatial.wgsl"
#include "include/lighting.wgsl"

struct Material {
    albedo: vec4f,
    roughness: f32,
    unshaded: u32,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;

const FOG = true;
const DIFFUSE = DIFFUSE_BURLEY;
const SPECULAR_LIGHT = true;
const SHADOWS = true;

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) draw: u32,
    @location(1) view_position: vec3f,
    @location(2) view_normal: vec3f,
}

@vertex
fn vs(in: VertexIn) -> Varyings {
    load_vertex(in);
    place_vertex();
    return Varyings(clip_position(), DRAW, VERTEX, NORMAL);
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
    NORMAL = in.view_normal;
    let glass = materials[MATERIAL];
    ALBEDO = glass.albedo.rgb;
    ALPHA = glass.albedo.a;
    ROUGHNESS = glass.roughness;
    if (glass.unshaded != 0u) {
        return unlit();
    }
    return lit();
}
