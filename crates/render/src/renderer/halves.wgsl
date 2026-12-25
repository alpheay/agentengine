// Blend a layer of half the size over the scene. What is in it is soft, but the things in front of it are not, so each
// pixel listens to those of its four neighbours that lie at its own distance.
@group(0) @binding(0) var depths: texture_2d<f32>;
@group(0) @binding(1) var small: texture_2d<f32>;
@group(0) @binding(2) var edges: texture_2d<f32>;
@group(0) @binding(3) var smoothly: sampler;

struct Corner {
    @builtin(position) clip: vec4f,
    // From a small pixel to its place in the texture of all layers.
    @location(0) @interpolate(flat) way: vec2i,
}
@vertex
fn vs(@builtin(vertex_index) vertex: u32, @builtin(instance_index) way: u32) -> Corner {
    let clip = vec4f(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0, 0.0, 1.0);
    return Corner(clip, vec2i(vec2u(way & 0xffffu, way >> 16u)) - 0x8000);
}

struct Around {
    // The first and the last of the four small pixels.
    a: vec2i,
    d: vec2i,
    // How much farther each of them is than this pixel, or nearer.
    apart: vec4f,
}
fn around(pixel: vec2i) -> Around {
    let here = textureLoad(depths, pixel, 0).r;
    let last = vec2i(textureDimensions(depths)) - 1;
    // The middle of a small pixel is the corner between its four large ones, whose last one told it the depth.
    let first = (pixel - 1) >> vec2u(1u);
    let a = max(first, vec2i(0));
    let d = min(first + 1, last >> vec2u(1u));
    let there = vec4f(textureLoad(depths, min(a * 2 + 1, last), 0).r,
                      textureLoad(depths, min(vec2i(d.x, a.y) * 2 + 1, last), 0).r,
                      textureLoad(depths, min(vec2i(a.x, d.y) * 2 + 1, last), 0).r,
                      textureLoad(depths, min(d * 2 + 1, last), 0).r);
    // The depth is 1 near and 0 far away.
    return Around(a, d, abs(there - here) / max(max(there, vec4f(here)), vec4f(1e-9)));
}
@fragment
fn fs_edges(in: Corner) -> @location(0) vec4f {
    return vec4f(f32(any(around(vec2i(in.clip.xy)).apart >= vec4f(0.02))));
}

@fragment
fn fs(in: Corner) -> @location(0) vec4f {
    let pixel = vec2i(in.clip.xy);
    if textureLoad(edges, pixel, 0).r == 0.0 {
        let size = vec2f((vec2i(textureDimensions(depths)) + 1) >> vec2u(1u));
        let at = clamp(in.clip.xy * 0.5, vec2f(0.5), size - 0.5);
        return textureSampleLevel(small, smoothly, (at + vec2f(in.way)) / vec2f(textureDimensions(small)), 0.0);
    }
    let near = around(pixel);
    let a = in.way + near.a;
    let d = in.way + near.d;
    let part = select(vec2f(0.25), vec2f(0.75), (pixel & vec2i(1)) == vec2i(0));
    let share = vec4f(1.0 - part, part);
    let weight = (share.xzxz * share.yyww + 0.001) / (0.001 + near.apart * near.apart);
    let sum = textureLoad(small, a, 0) * weight.x + textureLoad(small, vec2i(d.x, a.y), 0) * weight.y
            + textureLoad(small, vec2i(a.x, d.y), 0) * weight.z + textureLoad(small, d, 0) * weight.w;
    return sum / dot(weight, vec4f(1.0));
}
