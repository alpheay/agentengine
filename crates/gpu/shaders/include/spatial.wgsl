// Everything between a mesh and its material: vertex() and fragment() of a
// material read and write the capitalized variables below.
#include "frame.wgsl"
#include "air.wgsl"
#include "exit.wgsl"

struct VertexIn {
    @builtin(vertex_index) vertex: u32,
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3f,
    @location(1) normal: vec2f,
    @location(2) tangent: vec2f,
    @location(3) color: vec4f,
    @location(4) uv: vec2f,
    @location(5) uv2: vec2f,
}

var<private> DRAW: u32;
// Each draw binds its own row of parameters. With a fixed index the compiler works out
// once per draw what does not change within it, instead of for every pixel.
const MATERIAL: u32 = 0u;

var<private> VERTEX: vec3f;
var<private> NORMAL: vec3f;
var<private> TANGENT: vec3f;
var<private> BINORMAL: vec3f;
var<private> UV: vec2f;
var<private> UV2: vec2f;
var<private> COLOR: vec4f;
var<private> POSITION: vec4f;
var<private> INSTANCE_CUSTOM: vec4f;
var<private> INSTANCE_ID: i32;
var<private> VERTEX_ID: i32;
var<private> MODEL_MATRIX: mat4x4f;
var<private> MODELVIEW_MATRIX: mat4x4f;
var<private> NORMAL_TO_VIEW: mat3x3f;

var<private> VIEW: vec3f;
var<private> SCREEN_UV: vec2f;
var<private> FRAGCOORD: vec4f;

// Whether a pixel is one of those that go first when so much of a surface is gone, from 0 to 1. The pattern is the same
// for all surfaces, so that one behind another does not show in its gaps.
fn is_sieved(at: vec2f, gone: f32) -> bool {
    let p = vec2u(at) & vec2u(3u);
    let q = p.x ^ p.y;
    let order = ((q & 1u) << 3u) | ((p.y & 1u) << 2u) | (q & 2u) | ((p.y & 2u) >> 1u);
    return gone * 16.0 > f32(order) + 0.5;
}
var<private> FRONT_FACING: bool;
var<private> ALBEDO: vec3f = vec3f(1.0);
var<private> ALPHA: f32 = 1.0;
var<private> EMISSION: vec3f;
var<private> ROUGHNESS: f32 = 1.0;
var<private> METALLIC: f32;
var<private> SPECULAR: f32 = 0.5;
var<private> BACKLIGHT: vec3f;
var<private> AO: f32 = 1.0;
var<private> AO_LIGHT_AFFECT: f32;
var<private> NORMAL_MAP: vec3f = vec3f(0.5);
var<private> NORMAL_MAP_DEPTH: f32 = 1.0;

fn from_rows(r: array<vec4f, 3>) -> mat4x4f {
    return transpose(mat4x4f(r[0], r[1], r[2], vec4f(0.0, 0.0, 0.0, 1.0)));
}

fn from_octahedron(e: vec2f) -> vec3f {
    let z = 1.0 - abs(e.x) - abs(e.y);
    let t = max(-z, 0.0);
    return normalize(vec3f(e.x - select(-t, t, e.x >= 0.0), e.y - select(-t, t, e.y >= 0.0), z));
}

// Where one instance stands and what it carries. A fragment can ask for it too, with the
// number of its instance, instead of receiving from every vertex what all of them share.
fn load_instance(instance: u32) {
    let item = instances[instance];
    DRAW = item.draw;
    COLOR = vec4f(unpack2x16float(item.color.x), unpack2x16float(item.color.y));
    INSTANCE_CUSTOM = vec4f(unpack2x16float(item.custom.x), unpack2x16float(item.custom.y));
    MODEL_MATRIX = from_rows(item.model);
    // Subtract the camera before rotating. Near objects keep full precision far
    // from the origin.
    let rotation = mat3_from4(frame.view);
    let linear = mat3_from4(MODEL_MATRIX);
    let turned = rotation * linear;
    MODELVIEW_MATRIX = mat4x4f(
        vec4f(turned[0], 0.0),
        vec4f(turned[1], 0.0),
        vec4f(turned[2], 0.0),
        vec4f(rotation * (MODEL_MATRIX[3].xyz - frame.camera), 1.0));
    if (draws[DRAW].mode & 8u) != 0u {
        // Godot keeps normals upright on the node, but turns them by the plain matrix of
        // the copy, also in a squeezed one. The copy's own matrix is the node's inverse
        // times `linear`, and the node's cofactors times that inverse are these.
        let node = mat3_from4(from_rows(draws[DRAW].model));
        let unit = node * (1.0 / length(node[0]));
        NORMAL_TO_VIEW = rotation * cofactor(unit * transpose(unit)) * linear;
    } else {
        let sides = cofactor(linear);
        NORMAL_TO_VIEW = rotation * (sides * sign(dot(linear[0], sides[0])));
    }
}

fn load_vertex(in: VertexIn) {
    load_instance(in.instance);
    VERTEX = in.position;
    NORMAL = from_octahedron(in.normal * 2.0 - 1.0);
    // The sign of the second coordinate carries the side of the binormal.
    let tangent = in.tangent * 2.0 - 1.0;
    TANGENT = from_octahedron(vec2f(tangent.x, abs(tangent.y) * 2.0 - 1.0));
    BINORMAL = normalize(cross(NORMAL, TANGENT) * sign(tangent.y));
    UV = in.uv;
    UV2 = in.uv2;
    COLOR *= in.color;
    INSTANCE_ID = i32(in.instance - draws[DRAW].first_instance);
    VERTEX_ID = i32(in.vertex);
}

// From the mesh's space to the camera's, after the material moved the vertex.
fn place_vertex() {
    VERTEX = (MODELVIEW_MATRIX * vec4f(VERTEX, 1.0)).xyz;
    NORMAL = normalize(NORMAL_TO_VIEW * NORMAL);
    TANGENT = normalize(NORMAL_TO_VIEW * TANGENT);
    BINORMAL = normalize(NORMAL_TO_VIEW * BINORMAL);
}

fn clip_position() -> vec4f {
    return frame.clip * vec4f(VERTEX, 1.0);
}
fn clip_custom() -> vec4f {
    return vec4f(POSITION.x, -POSITION.y, 0.5 * (POSITION.z + POSITION.w), POSITION.w);
}
fn shadow_position() -> vec4f {
    return frame.clip * vec4f(VERTEX + VERTEX * frame.shadow_bias / dot(VERTEX, VERTEX), 1.0);
}

// Where a pixel lies in front of the camera, the inverse of `clip_position`.
fn view_position(at: vec4f) -> vec3f {
    let c = frame.clip;
    let z = (at.z * c[3].w - c[3].z) / (c[2].z - at.z * c[2].w);
    let picture = vec2f(-1.0, 1.0) + at.xy * frame.pixel * vec2f(2.0, -2.0);
    let flat = picture * (c[2].w * z + c[3].w) - c[2].xy * z - c[3].xy;
    return vec3f(flat / vec2f(c[0].x, c[1].y), z);
}

fn load_fragment(draw: u32, clip: vec4f, view_position: vec3f, front: bool) {
    DRAW = draw;
    VERTEX = view_position;
    VIEW = -normalize(view_position);
    FRAGCOORD = clip;
    SCREEN_UV = clip.xy * frame.pixel;
    FRONT_FACING = front;
    // The node's transform, also for one instance of many.
    MODEL_MATRIX = from_rows(draws[draw].model);
}

fn apply_normal_map() {
    let slope = NORMAL_MAP.xy * 2.0 - 1.0;
    let up = sqrt(max(0.0, 1.0 - dot(slope, slope)));
    NORMAL = normalize(mix(NORMAL, TANGENT * slope.x + BINORMAL * slope.y + NORMAL * up, NORMAL_MAP_DEPTH));
}

fn fog_at(point: vec3f) -> vec4f {
    var color = frame.fog_color;
    if SKY_SIDES {
        color = fog_side(point);
    }
    if frame.sun_scatter > 0.001 {
        let view = normalize(point);
        color += frame.fill_color * pow(max(dot(view, frame.fill), 0.0), 8.0) * frame.sun_scatter;
        color += frame.sun_color * pow(max(dot(view, frame.sun), 0.0), 8.0) * frame.sun_scatter;
    }
    let depth = smoothstep(frame.fog_begin, frame.fog_end, length(point));
    let fog = vec4f(color, pow(depth, frame.fog_curve) * frame.fog_density);
    if AIR != 0u {
        let both = air_and_fog(fog, point);
        COVERED = both.a;
        HAZE = both.rgb * both.a;
        return both;
    }
    return fog;
}
// In a picture with air: how much of this pixel the last `fog_at` found covered by air and fog, and their light.
var<private> COVERED: f32;
var<private> HAZE: vec3f;

// What a lit surface throws back, in sRGB. Between the points of a tiny triangle and its edge a color can grow far beyond
// theirs. The range of the display ends that at white, and light would be a spark.
fn sound_color(color: vec3f) -> vec3f {
    if SCENE_LIGHT {
        return saturate(color);
    }
    return max(color, vec3f(0.0));
}

// A plain color, whatever the light.
fn unlit_surface() -> SurfaceLight {
    let albedo = srgb_to_linear(max(ALBEDO, vec3f(0.0)));
    var color = albedo;
    if FOG && frame.fog > 0.0 {
        let fog = fog_at(VERTEX);
        color = mix(color, fog.rgb, fog.a);
    }
    var out: SurfaceLight;
    out.color = color;
    out.alpha = ALPHA;
    out.albedo = albedo;
    out.normal = NORMAL;
    out.roughness = 1.0;
    out.occlusion = 1.0;
    out.emission = albedo;
    return out;
}
fn unlit() -> vec4f {
    // The two conversions are approximations and darken deep shades a little.
    // Colours that were chosen in Godot expect that, so convert without fog too.
    return surface_exit(unlit_surface());
}
