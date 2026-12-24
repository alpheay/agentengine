//! pass=transparent blend=mix cull=none depth=none reads=scene
// Darkens corners and the ground below things. Draw it once, with a triangle over the whole picture, before
// everything else that blends.
#include "include/spatial.wgsl"

struct Material {
    // How far around a point it looks, in metres, and how dark it gets.
    radius: f32,
    strength: f32,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;

const FOG = false;

@vertex
fn vs(in: VertexIn) -> @builtin(position) vec4f {
    return vec4f(in.position.xy, 0.5, 1.0);
}

fn place(pixel: vec2f) -> vec3f {
    let depth = scene_depth(pixel * frame.pixel).r;
    return view_position(vec4f(pixel, max(depth, 1e-7), 1.0));
}

// The step to a neighbour that belongs to the same surface.
fn edge(center: vec3f, a: vec3f, b: vec3f) -> vec3f {
    let left = center - a;
    let right = b - center;
    return select(right, left, abs(left.z) < abs(right.z));
}

@fragment
fn fs(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let m = materials[MATERIAL];
    let depth = scene_depth(at.xy * frame.pixel).r;
    let center = place(at.xy);
    let x = edge(center, place(at.xy - vec2f(1.0, 0.0)), place(at.xy + vec2f(1.0, 0.0)));
    let y = edge(center, place(at.xy + vec2f(0.0, 1.0)), place(at.xy - vec2f(0.0, 1.0)));
    let normal = normalize(cross(x, y));
    // Pixels for a metre at this distance.
    let scale = 0.5 * frame.viewport.y * frame.clip[1].y / (-frame.clip[2].w * -center.z + frame.clip[3].w);
    let reach = clamp(m.radius * scale, 3.0, 0.25 * frame.viewport.y);
    let radius = reach / scale;
    // Four neighbouring pixels share one spiral of points and take the mean, see `soft.wgsl`. It is turned from four to
    // four, or something narrow would leave a copy of itself for every point.
    let odd = vec2i(at.xy) & vec2i(1);
    let block = floor(at.xy * 0.5);
    let turned = 6.2831853 * fract(52.9829189 * fract(dot(block, vec2f(0.06711056, 0.00583715))));
    const COUNT = 32;
    var sum = 0.0;
    for (var i = 0; i < COUNT; i++) {
        let n = f32(i * 4 + odd.x + odd.y * 2);
        let angle = n * 2.39996323 + turned;
        let part = (n + 0.5) / f32(COUNT * 4);
        let ray = place(at.xy + vec2f(cos(angle), sin(angle)) * reach * part) - center;
        let far = dot(ray, ray);
        let above = max(dot(ray, normal) - 0.02 * radius, 0.0);
        let near = max(1.0 - far / (radius * radius), 0.0);
        sum += above * near / (far + 0.0004 * radius * radius) * radius * part;
    }
    var dark = 1.0 - exp(-m.strength * sum * 3.0 / f32(COUNT));
    // Not across the edge of a thing.
    let side = 0.5 - vec2f(odd);
    let same = 0.05 * -center.z;
    dark += side.x * dpdxFine(dark) * f32(abs(dpdxFine(center.z)) < same);
    dark += side.y * dpdyFine(dark) * f32(abs(dpdyFine(center.z)) < same);
    if depth <= 0.0 {
        discard;
    }
    // Fog hides corners too.
    let clear = 1.0 - select(0.0, fog_at(center).a, frame.fog > 0.0);
    return vec4f(0.02, 0.02, 0.05, dark * clear);
}
