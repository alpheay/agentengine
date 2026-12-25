// Terrain as it is drawn, for the ground itself and for what grows on it. A shader that includes this has a texture
// `heights` with the corners of a grid.

// Heights on the triangles of a grid whose cells are `wide` times as large. `at` counts in cells of the finest one.
fn height_of(at: vec2f, wide: f32) -> f32 {
    let last = vec2f(textureDimensions(heights)) - 1.0;
    let place = clamp(at, vec2f(0.0), last) / wide;
    let corner = min(floor(place), max(last / wide - 1.0, vec2f(0.0)));
    let part = place - corner;
    let first = vec2i(corner * wide);
    let step = i32(wide);
    let east = textureLoad(heights, first + vec2i(step, 0), 0).r;
    let south = textureLoad(heights, first + vec2i(0, step), 0).r;
    if part.x + part.y <= 1.0 {
        let near = textureLoad(heights, first, 0).r;
        return near + (east - near) * part.x + (south - near) * part.y;
    }
    let far = textureLoad(heights, first + step, 0).r;
    return far + (south - far) * (1.0 - part.x) + (east - far) * (1.0 - part.y);
}

// `level` 0 has every corner, and each further one half as many. Between two it goes over slowly, so that nothing jumps.
fn drawn_height(at: vec2f, level: f32) -> f32 {
    let fine = floor(level);
    let height = height_of(at, exp2(fine));
    if level - fine < 0.001 {
        return height;
    }
    return mix(height, height_of(at, exp2(fine + 1.0)), level - fine);
}

// How coarse the ground is where a pixel covers this many metres. A cell never gets smaller than 6 pixels.
// `GROUND_PIXELS` in scenery/terrain.rs is the same number.
fn ground_level(pixel: f32, cell: f32) -> f32 {
    return clamp(log2(max(pixel * 6.0 / cell, 1e-6)), 0.0, 5.0);
}

// Metres that a pixel covers at a point. `detail` has those at one metre from the eye, and for a camera without
// perspective those everywhere.
fn pixel_at(point: vec3f, eye: vec3f, detail: vec2f) -> f32 {
    return detail.x * distance(point, eye) + detail.y;
}

fn chance(at: vec2i, which: u32) -> f32 {
    var h = u32(at.x) * 0x8da6b343u ^ u32(at.y) * 0xd8163841u ^ which * 0xcb1ab31fu;
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = (h ^ (h >> 12u)) * 0x297a2d39u;
    return f32((h ^ (h >> 15u)) >> 8u) * (1.0 / 16777216.0);
}

// Soft spots of about one metre, from 0 to 1.
fn spots(at: vec2f) -> f32 {
    let cell = floor(at);
    let part = at - cell;
    let soft = part * part * (3.0 - 2.0 * part);
    let c = vec2i(cell);
    let top = mix(chance(c, 0u), chance(c + vec2i(1, 0), 0u), soft.x);
    let below = mix(chance(c + vec2i(0, 1), 0u), chance(c + vec2i(1, 1), 0u), soft.x);
    return mix(top, below, soft.y);
}

// Where the air pushes something at a place, in metres for something one metre high. `wind` has its direction on the
// ground times its strength, how uneven it is, and the time.
fn blown(at: vec2f, wind: vec4f, own: f32) -> vec2f {
    let strength = length(wind.xy);
    if strength < 1e-4 {
        return vec2f(0.0);
    }
    let along = wind.xy / strength;
    let time = wind.w;
    // Gusts run over the land, and everything trembles a little by itself.
    let place = dot(at, along) - time * (2.0 + 6.0 * strength);
    let side = dot(at, vec2f(-along.y, along.x));
    let wave = 0.5 + 0.5 * sin(place * 0.21 + 1.7 * sin(side * 0.11 + time * 0.13));
    let gust = mix(0.65, wave * wave * 1.5 + 0.12, wind.z);
    let sway = sin(time * (1.7 + strength) + own * 6.2831853 + dot(at, vec2f(0.31, 0.47)));
    let shake = sin(time * 5.3 + own * 17.0 + dot(at, vec2f(1.7, 2.3)));
    let push = strength * (gust + 0.22 * sway * (0.4 + gust) + 0.05 * shake);
    let across = strength * 0.14 * sin(time * 1.3 + own * 11.0 + side * 0.4);
    return along * push + vec2f(-along.y, along.x) * across;
}
