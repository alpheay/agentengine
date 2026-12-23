// Parts of a surface that are soft enough to work out at half the width and
// height. The entry point `fs_half` draws them before the solid scene, and the
// surface itself looks them up. Without `EARLY` it works them out in place.
override EARLY: bool = false;

@group(3) @binding(0) var early_first: texture_2d<f32>;
@group(3) @binding(1) var early_second: texture_2d<f32>;

struct Early {
    // The last number says which draw it belongs to.
    @location(0) first: vec4f,
    @location(1) second: vec4f,
}

fn early_owner(draw: u32) -> f32 {
    return f32(draw + 1u);
}

// Mix the closest small pixels of the same draw. At its outline they may all
// belong to something else, so look a little further there.
fn early_parts(clip: vec4f, draw: u32) -> Early {
    let pixel = vec2i(clip.xy);
    let first = (pixel - 1) >> vec2u(1u);
    let part = vec2f(pixel - first * 2) * 0.5 - 0.25;
    let last = vec2i(textureDimensions(early_first)) - 1;
    let owner = early_owner(draw);
    // Inside the silhouette all four weights belong to us. The sampler can
    // do both bilinear blends there. Use the actual half size for odd extents.
    let uv = clip.xy * 0.5 / vec2f(textureDimensions(early_first));
    if all(textureGather(3, early_first, linear_clamp, uv) == vec4f(owner)) {
        return Early(textureSampleLevel(early_first, linear_clamp, uv, 0.0),
                     textureSampleLevel(early_second, linear_clamp, uv, 0.0));
    }
    var sum = Early();
    var weights = 0.0;
    for (var i = 0; i < 4; i++) {
        let step = vec2i(i & 1, i >> 1u);
        let at = clamp(first + step, vec2i(0), last);
        let a = textureLoad(early_first, at, 0);
        let share = mix(1.0 - part, part, vec2f(step));
        let weight = select(0.0, share.x * share.y, a.a == owner);
        sum.first += a * weight;
        sum.second += textureLoad(early_second, at, 0) * weight;
        weights += weight;
    }
    if weights == 0.0 {
        for (var i = 0; i < 16; i++) {
            let at = clamp(first + vec2i(i & 3, i >> 2u) - 1, vec2i(0), last);
            let a = textureLoad(early_first, at, 0);
            let weight = select(0.0, 1.0, a.a == owner);
            sum.first += a * weight;
            sum.second += textureLoad(early_second, at, 0) * weight;
            weights += weight;
        }
        if weights == 0.0 {
            return Early(vec4f(1.0), vec4f(0.0));
        }
    }
    return Early(sum.first / weights, sum.second / weights);
}

// The second picture between its four closest pixels.
fn early_smooth(clip: vec4f) -> vec4f {
    let uv = clip.xy * 0.5 / vec2f(textureDimensions(early_second));
    return textureSampleLevel(early_second, linear_clamp, uv, 0.0);
}
