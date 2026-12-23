struct Varyings {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(linear) uv: vec2f,
    @location(1) color: vec4f,
    @location(2) @interpolate(flat) layer: u32,
    @location(3) @interpolate(flat) clip: vec4f,
    @location(4) @interpolate(flat) mask: u32,
}
@group(0) @binding(0) var pixels: texture_2d_array<f32>;
@group(0) @binding(1) var filtering: sampler;

@vertex fn canvas(
    @location(0) point: vec2f,
    @location(1) uv: vec2f,
    @location(2) color: vec4f,
    @location(3) layer: u32,
    @location(4) transform: vec4f,
    @location(5) clip: vec4f,
    @location(6) opacity: f32,
    @location(7) mask: u32,
) -> Varyings {
    var v: Varyings;
    v.position = vec4f((point + transform.zw) * transform.xy + vec2f(-1, 1), 0, 1);
    v.uv = uv;
    v.color = vec4f(color.rgb, color.a * opacity);
    v.layer = layer;
    v.clip = clip;
    v.mask = mask;
    return v;
}

// Metal quantizes bilinear weights. Rebuilding the two linear blends at
// magnification avoids visible repeated rounding bands on tiled images.
fn repeat_texel(coord: vec2i, size: vec2i) -> vec4f {
    return textureLoad(pixels, (coord % size + size) % size, 0, 0);
}

@fragment fn sample_canvas(v: Varyings) -> @location(0) vec4f {
    let uv = clamp(v.uv, v.clip.xy, v.clip.zw);
    let size = vec2i(textureDimensions(pixels));
    let p = uv * vec2f(size) - vec2f(0.5);
    let dx = dpdx(uv);
    let dy = dpdy(uv);
    let magnified = max(length(dx * vec2f(size)), length(dy * vec2f(size))) <= 1.0;
    if v.mask == 2u && magnified {
        let start = vec2i(floor(p));
        let f = fract(p);
        let a = repeat_texel(start, size);
        let b = repeat_texel(start + vec2i(1, 0), size);
        let c = repeat_texel(start + vec2i(0, 1), size);
        let d = repeat_texel(start + vec2i(1), size);
        return v.color * mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
    }
    let texel = textureSampleGrad(pixels, filtering, uv, v.layer, dx, dy);
    return v.color * select(texel, vec4f(1, 1, 1, texel.r), v.mask == 1u);
}
