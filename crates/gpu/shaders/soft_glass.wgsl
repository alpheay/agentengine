//! pass=transparent blend=mix cull=back depth=read
// Clear glass: seen from the side it is less clear, and it keeps its highlights. The color and the roughness
// belong to the copy.
#include "include/spatial.wgsl"
#include "include/soft.wgsl"

struct Material {
    tint: vec4f,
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
    @location(3) color: vec4f,
    @location(4) @interpolate(flat) roughness: f32,
}

@vertex
fn vs(in: VertexIn) -> Varyings {
    load_vertex(in);
    place_vertex();
    return Varyings(clip_position(), DRAW, VERTEX, NORMAL, COLOR, INSTANCE_CUSTOM.y);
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
    let glass = in.color * materials[MATERIAL].tint;
    NORMAL = in.view_normal;
    ALBEDO = glass.rgb;
    ROUGHNESS = in.roughness;
    let light = soft_surface(vec3f(0.0));
    let color = surface_held(light).rgb;
    let rim = pow(1.0 - saturate(dot(normalize(NORMAL), VIEW)), 3.0);
    let seen = shown_color(color);
    let shine = saturate(max(seen.r, max(seen.g, seen.b)) - 0.75) * 2.0;
    return vec4f(surface_exit(light).rgb, scene_alpha(saturate(glass.a + rim * 0.35 + shine), color));
}
