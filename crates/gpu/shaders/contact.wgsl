//! pass=transparent blend=mix cull=none depth=none reads=scene size=half
// Darkens corners and the ground below things. Draw it once, with a triangle over the whole picture, before
// everything else that blends.
//
// It is worked out for every second pixel in each direction, `fs_half`. Each of these looks at one of 64 parts of the
// points around it, in a pattern of eight by eight, and `fs_over` takes the mean of as many. So every pixel of the
// picture has seen a thousand points: with fewer, a straight edge shows as stripes beside it. `fs` does all of it in
// place, with more grain, for a renderer that draws nothing at half the size.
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

fn depth_at(pixel: vec2i) -> f32 {
    return textureLoad(scene_depth_texture, clamp(pixel, vec2i(0), vec2i(frame.viewport) - 1), 0).r;
}

// The point that the middle of a pixel of the picture shows, also while drawing at half the size.
fn place(pixel: vec2i) -> vec3f {
    let at = (vec2f(pixel) + 0.5) / (frame.viewport * frame.pixel);
    return view_position(vec4f(at, max(depth_at(pixel), 1e-7), 1.0));
}

// The step to a neighbour that belongs to the same surface.
fn edge(center: vec3f, a: vec3f, b: vec3f) -> vec3f {
    let left = center - a;
    let right = b - center;
    return select(right, left, abs(left.z) < abs(right.z));
}

// How far it looks at this distance: in pixels, and in metres.
fn reach_at(center: vec3f) -> vec2f {
    let scale = 0.5 * frame.viewport.y * frame.clip[1].y / (-frame.clip[2].w * -center.z + frame.clip[3].w);
    let reach = clamp(materials[MATERIAL].radius * scale, 3.0, 0.25 * frame.viewport.y);
    return vec2f(reach, reach / scale);
}

// Look at `count` points of a spiral with `count * share` of them, beginning with `first`.
fn darkness(pixel: vec2i, center: vec3f, first: i32, share: i32, count: i32, turned: f32) -> f32 {
    let x = edge(center, place(pixel - vec2i(1, 0)), place(pixel + vec2i(1, 0)));
    let y = edge(center, place(pixel + vec2i(0, 1)), place(pixel - vec2i(0, 1)));
    let normal = normalize(cross(x, y));
    let far_away = reach_at(center);
    let radius = far_away.y;
    var sum = 0.0;
    for (var i = 0; i < count; i++) {
        let n = f32(i * share + first);
        let angle = n * 2.39996323 + turned;
        let part = (n + 0.5) / f32(count * share);
        let away = vec2i(floor(vec2f(cos(angle), sin(angle)) * far_away.x * part + 0.5));
        let there = pixel + away;
        // Outside of the picture the depth of its border would float above the ground. Pictures without a tone have always
        // had the dark rim that comes of it, and stay as they are.
        if SCENE_LIGHT && (any(there < vec2i(0)) || any(there >= vec2i(frame.viewport))) {
            continue;
        }
        let ray = place(there) - center;
        let far = dot(ray, ray);
        let above = max(dot(ray, normal) - 0.02 * radius, 0.0);
        let near = max(1.0 - far / (radius * radius), 0.0);
        sum += above * near / (far + 0.0004 * radius * radius) * radius * part;
    }
    return 1.0 - exp(-materials[MATERIAL].strength * sum * 3.0 / f32(count));
}

// Fog hides corners too.
fn shade(dark: f32, center: vec3f) -> vec4f {
    let clear = 1.0 - select(0.0, fog_at(center).a, frame.fog > 0.0);
    const COLOR_OF_IT = vec3f(0.02, 0.02, 0.05);
    if SCENE_LIGHT {
        let held = light_to_scene(srgb_to_linear(COLOR_OF_IT));
        return vec4f(held, scene_alpha(dark * clear, held));
    }
    return vec4f(COLOR_OF_IT, dark * clear);
}

// The darkness, and the plane that it lies on: depth is linear in the picture, so a step to the side and one down are
// all it takes to tell the depth of the same plane at another pixel.
@fragment
fn fs_half(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let small = vec2i(at.xy);
    let pixel = small * 2 + 1;
    let depth = depth_at(pixel);
    if depth <= 0.0 {
        return vec4f(0.0);
    }
    // Any four by four of them have points that are spread evenly, too.
    let fine = (small.x & 3) + (small.y & 3) * 4;
    let coarse = ((small.x >> 2u) & 1) + ((small.y >> 2u) & 1) * 2;
    let dark = darkness(pixel, place(pixel), fine * 4 + coarse, 64, 16, 0.0);
    let left = depth - depth_at(pixel - vec2i(1, 0));
    let right = depth_at(pixel + vec2i(1, 0)) - depth;
    let above = depth - depth_at(pixel - vec2i(0, 1));
    let below = depth_at(pixel + vec2i(0, 1)) - depth;
    let across = select(right, left, abs(left) < abs(right));
    let down = select(below, above, abs(above) < abs(below));
    // Relative, because the numbers of the target are small.
    return vec4f(dark, depth, across / depth, down / depth);
}

@fragment
fn fs_over(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(at.xy);
    if depth_at(pixel) <= 0.0 {
        discard;
    }
    let center = place(pixel);
    let reach = reach_at(center);
    let near = 0.15 * reach.y;
    // Between four of the small pixels, so that each sample is the mean of all four. Where it looks around only a
    // little there are points enough, and the mean of four by four keeps it sharp.
    let size = vec2f(textureDimensions(scene_color_texture));
    let middle = vec2f((pixel - 1) >> vec2u(1u)) + 1.0;
    let step = clamp(reach.x / 40.0, 1.0, 2.0);
    var sum = 0.0;
    var weights = 0.0;
    for (var i = 0; i < 16; i++) {
        let other = clamp(middle + (vec2f(vec2i(i & 3, i >> 2u)) - 1.5) * step, vec2f(0.5), size - 0.5);
        let seen = textureSampleLevel(scene_color_texture, linear_clamp, other / size, 0.0);
        // Where this pixel would be on the plane of the other.
        let there = seen.y * (1.0 + dot(vec2f(pixel) - other * 2.0, seen.zw));
        let apart = (view_position(vec4f(at.xy, max(there, 1e-7), 1.0)).z - center.z) / near;
        let weight = 1.0 / (0.01 + apart * apart * apart * apart);
        sum += seen.x * weight;
        weights += weight;
    }
    return shade(sum / weights, center);
}

@fragment
fn fs(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(at.xy);
    // Four neighbouring pixels share one spiral of points and take the mean, see `soft.wgsl`. It is turned from four to
    // four, or something narrow would leave a copy of itself for every point.
    let odd = pixel & vec2i(1);
    let block = floor(at.xy * 0.5);
    let turned = 6.2831853 * fract(52.9829189 * fract(dot(block, vec2f(0.06711056, 0.00583715))));
    let center = place(pixel);
    var dark = darkness(pixel, center, odd.x + odd.y * 2, 4, 32, turned);
    // Not across the edge of a thing.
    let side = 0.5 - vec2f(odd);
    let same = 0.05 * -center.z;
    dark += side.x * dpdxFine(dark) * f32(abs(dpdxFine(center.z)) < same);
    dark += side.y * dpdyFine(dark) * f32(abs(dpdyFine(center.z)) < same);
    if depth_at(pixel) <= 0.0 {
        discard;
    }
    return shade(dark, center);
}
