//! pass=compute
// How much of the light from everywhere arrives at each point that can be seen, from the depth of the solid scene.
//
// `levels` turns the depth into distances and makes smaller pictures of them, `measure` looks for what stands in the
// way, and `calm` takes the mean of the neighbours on the same surface. The light of a material reads the result, see
// `ambient_seen` in `include/seen.wgsl`. So the sun, the lamps, fog and the sky never get darker.
//
// The measure is the one of "Practical Realtime Strategies for Accurate Indirect Occlusion" (Jimenez, Wu, Pesce and
// Jarabo, 2016): in slices through the eye the highest thing to either side is found, and the light between the two is
// known exactly. What is further away than the radius counts less and less, so a figure leaves no dark rim on a wall far
// behind it.

struct Params {
    // Of the picture in small pixels, which can end within the last one.
    size: vec2f,
    // Half of what can be seen at distance 1.
    half_view: vec2f,
    // Of the projection: rows z and w of its last two columns.
    clip: vec4f,
    // In metres, and the longest way that is looked at in pixels.
    radius: f32,
    longest: f32,
    // Darker above 1.
    power: f32,
    slices: f32,
    steps: f32,
    // 1 if nobody knows what is outside of the picture. 0 takes its border for that, as older pictures do.
    open: f32,
    // Of the middle of the picture, for an eye that looks past it.
    shift: vec2f,
}
@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var raw: texture_depth_2d;
@group(0) @binding(2) var distances: texture_2d<f32>;
@group(0) @binding(3) var measured: texture_2d<f32>;
@group(0) @binding(4) var level_1: texture_storage_2d<r32float, write>;
@group(0) @binding(5) var level_2: texture_storage_2d<r32float, write>;
@group(0) @binding(6) var level_3: texture_storage_2d<r32float, write>;
@group(0) @binding(7) var level_4: texture_storage_2d<r32float, write>;

const PI: f32 = 3.14159265358979;

// Along the view, from the depth of the card.
fn far_away(depth: f32) -> f32 {
    let c = params.clip;
    return -(depth * c.w - c.z) / (c.x - depth * c.y);
}
// The point that is seen at this place of the picture, in small pixels.
fn point_at(at: vec2f, distance: f32) -> vec3f {
    let c = params.clip;
    let picture = vec2f(-1.0, 1.0) + at / params.size * vec2f(2.0, -2.0);
    return vec3f((picture + params.shift) * (c.w - c.y * distance) * params.half_view, -distance);
}

// Pixels per metre at this distance.
fn scale_at(distance: f32) -> f32 {
    return params.size.y / (2.0 * params.half_view.y * (params.clip.w - params.clip.y * distance));
}
// In metres. Near the eye it is less than it should be, or the points would lie too far from each other.
fn radius_at(distance: f32) -> f32 {
    return min(params.radius, params.longest / scale_at(distance));
}

// --- Smaller and smaller pictures of the distance.

var<workgroup> block: array<array<f32, 16>, 16>;

// The mean of four, in which what is much nearer than the farthest counts little. A thin thing in front would otherwise
// be a wide one for all that is behind it.
fn joined(a: f32, b: f32, c: f32, d: f32) -> f32 {
    let four = vec4f(a, b, c, d);
    let most = max(max(a, b), max(c, d));
    let weight = saturate(1.0 - (most - four) / (0.75 * radius_at(most)));
    return dot(four, weight) / dot(weight, vec4f(1.0));
}

@compute @workgroup_size(16, 16)
fn levels(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_id) own: vec3u) {
    let last = vec2u(ceil(params.size)) - 1u;
    block[own.y][own.x] = far_away(textureLoad(raw, min(id.xy, last), 0));
    workgroupBarrier();
    for (var level = 1u; level <= 4u; level++) {
        let step = 1u << (level - 1u);
        if all(own.xy % vec2u(step * 2u) == vec2u(0u)) {
            let a = block[own.y][own.x];
            let mean = joined(a, block[own.y][own.x + step], block[own.y + step][own.x], block[own.y + step][own.x + step]);
            let at = id.xy >> vec2u(level);
            switch level {
                case 1u: { textureStore(level_1, at, vec4f(mean)); }
                case 2u: { textureStore(level_2, at, vec4f(mean)); }
                case 3u: { textureStore(level_3, at, vec4f(mean)); }
                default: { textureStore(level_4, at, vec4f(mean)); }
            }
            block[own.y][own.x] = mean;
        }
        workgroupBarrier();
    }
}

// --- What stands in the way.

@vertex
fn vs(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    return vec4f(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn raw_at(pixel: vec2i) -> f32 {
    return textureLoad(raw, clamp(pixel, vec2i(0), vec2i(ceil(params.size)) - 1), 0);
}

// The step from one pixel to the next on the surface of this one. Depth is even on a plane, so of the two sides the one
// is right that goes on as it began.
fn slope(pixel: vec2i, along: vec2i, here: f32, center: vec3f) -> vec3f {
    let a = raw_at(pixel - along);
    let b = raw_at(pixel + along);
    var before = abs(2.0 * a - raw_at(pixel - 2 * along) - here);
    var after = abs(2.0 * b - raw_at(pixel + 2 * along) - here);
    if params.open > 0.0 {
        // At the border one of the two is this pixel once more, and that looks like the evenest surface of all.
        before += f32(any(pixel < along));
        after += f32(any(pixel + along >= vec2i(ceil(params.size))));
    }
    let at = vec2f(pixel) + 0.5;
    if before < after {
        return center - point_at(at - vec2f(along), far_away(a));
    }
    return point_at(at + vec2f(along), far_away(b)) - center;
}

// The cosine between the eye and what is seen there, or `lowest` if it is too far away to count.
fn horizon(at: vec2f, away: f32, center: vec3f, eye: vec3f, radius: f32, lowest: f32) -> f32 {
    // The border lies beside the direction of this look, so open ground would be in its own way there.
    if params.open > 0.0 && (any(at < vec2f(0.0)) || any(at >= params.size)) {
        return lowest;
    }
    // Far from the pixel one look at a smaller picture is the mean of many, so that nothing narrow is met by chance.
    let level = clamp(i32(log2(max(away, 1.0)) - 2.0), 0, 4);
    let cell = clamp(vec2i(floor(at)), vec2i(0), vec2i(params.size) - 1) >> vec2u(u32(level));
    var distance: f32;
    if level == 0 {
        distance = far_away(textureLoad(raw, cell, 0));
    } else {
        distance = textureLoad(distances, cell, level - 1).r;
    }
    let ray = point_at((vec2f(cell) + 0.5) * f32(1 << u32(level)), distance) - center;
    let far = length(ray);
    let share = saturate((radius - far) / (0.6 * radius));
    return mix(lowest, dot(ray / max(far, 1e-6), eye), share);
}

fn angle(cosine: f32) -> f32 {
    return acos(clamp(cosine, -1.0, 1.0));
}

// How much light arrives, and how far away the surface is.
@fragment
fn measure(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(position.xy);
    let here = raw_at(pixel);
    if here <= 0.0 {
        return vec4f(1.0, far_away(0.0), 0.0, 1.0);
    }
    let away = far_away(here);
    let center = point_at(position.xy, away);
    let x = slope(pixel, vec2i(1, 0), here, center);
    let y = slope(pixel, vec2i(0, 1), here, center);
    let normal = normalize(cross(y, x));
    let parallel = params.clip.y == 0.0;
    let eye = select(-normalize(center), vec3f(0.0, 0.0, 1.0), parallel);

    // How large the radius is, also in the picture.
    let radius = radius_at(away);
    let reach = radius * scale_at(away);
    let seen = smoothstep(1.0, 3.5, reach);
    if seen <= 0.0 {
        return vec4f(1.0, away, 0.0, 1.0);
    }

    // Each of four by four pixels looks in other directions and at other distances, and `calm` takes the mean of them.
    let odd = pixel & vec2i(3);
    let number = f32(((odd.x ^ odd.y) & 1) * 8 + (odd.y & 1) * 4 + (((odd.x ^ odd.y) >> 1u) & 1) * 2 + ((odd.y >> 1u) & 1));
    let turned = (number + 0.5) / 16.0;
    let shifted = fract(0.5 + number * 0.56984029);

    var light = 0.0;
    for (var i = 0.0; i < params.slices; i += 1.0) {
        let phi = (i + turned) * PI / params.slices;
        let direction = vec3f(cos(phi), sin(phi), 0.0);
        let on_picture = vec2f(direction.x, -direction.y);
        let across = direction - eye * dot(direction, eye);
        let axis = normalize(cross(across, eye));
        let flat_normal = normal - axis * dot(normal, axis);
        let share = length(flat_normal);
        let cosine = saturate(dot(flat_normal, eye) / max(share, 1e-6));
        let lean = sign(dot(across, flat_normal)) * angle(cosine);
        // Nothing is lower than the surface itself.
        let lowest = vec2f(cos(lean + 0.5 * PI), cos(lean - 0.5 * PI));
        var highest = lowest;
        for (var j = 0.0; j < params.steps; j += 1.0) {
            // Closer together near the point, and never the pixel itself.
            let part = (j + shifted) / params.steps;
            let length = max(part * part * reach, 0.0) + 1.0;
            highest.x = max(highest.x, horizon(position.xy + on_picture * length, length, center, eye, radius, lowest.x));
            highest.y = max(highest.y, horizon(position.xy - on_picture * length, length, center, eye, radius, lowest.y));
        }
        let a = -angle(highest.y);
        let b = angle(highest.x);
        let sine = sin(lean);
        let first = (cosine + 2.0 * a * sine - cos(2.0 * a - lean)) * 0.25;
        let second = (cosine + 2.0 * b * sine - cos(2.0 * b - lean)) * 0.25;
        light += share * (first + second);
    }
    // One pixel may see more than all. Only the mean of its neighbours is right.
    return vec4f(mix(1.0, light / params.slices, seen), away, 0.0, 1.0);
}

// --- The mean of the neighbours.

// First along the rows and then down the columns.
override DOWN: bool = false;

// One over the distance is even on a plane, and without perspective the distance is.
fn even(distance: vec4f) -> vec4f {
    return select(1.0 / distance, distance, params.clip.y == 0.0);
}

// Five in a row, with half of the outer ones: each of the four directions counts the same.
@fragment
fn calm(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(position.xy);
    let last = vec2i(ceil(params.size)) - 1;
    let along = select(vec2i(1, 0), vec2i(0, 1), DOWN);
    var steps = vec4i(-2, -1, 1, 2);
    let place = select(pixel.x, pixel.y, DOWN);
    let end = select(last.x, last.y, DOWN);
    if params.open > 0.0 {
        // Behind the border is nobody, and the one four pixels further looks into the same direction.
        steps += 4 * vec4i(vec4i(place) + steps < vec4i(0)) - 4 * vec4i(vec4i(place) + steps > vec4i(end));
    }
    let own = textureLoad(measured, pixel, 0).xy;
    let a = textureLoad(measured, clamp(pixel + steps.x * along, vec2i(0), last), 0).xy;
    let b = textureLoad(measured, clamp(pixel + steps.y * along, vec2i(0), last), 0).xy;
    let c = textureLoad(measured, clamp(pixel + steps.z * along, vec2i(0), last), 0).xy;
    let d = textureLoad(measured, clamp(pixel + steps.w * along, vec2i(0), last), 0).xy;
    let there = vec4f(a.y, b.y, c.y, d.y);
    let e = even(there);
    let here = even(own.yyyy).x;
    // The surface goes on to both sides as it does to the evener one. Off this plane by the margin, one counts half.
    var slope = select(e.z - here, here - e.y, abs(e.x - 2.0 * e.y + here) < abs(e.w - 2.0 * e.z + here));
    if params.open > 0.0 && (place < 2 || place > end - 2) {
        slope = select(here - e.y, e.z - here, place < 2);
    }
    let plane = even(max(here + slope * vec4f(steps), vec4f(1e-6)));
    let apart = (there - plane) / max(0.05 * radius_at(own.y), 0.004 * own.y);
    let weight = vec4f(0.5, 1.0, 1.0, 0.5) / (1.0 + apart * apart * apart * apart);
    var light = (own.x + dot(weight, vec4f(a.x, b.x, c.x, d.x))) / (1.0 + dot(weight, vec4f(1.0)));
    if DOWN {
        light = pow(saturate(light), params.power);
    }
    return vec4f(light, own.y, 0.0, 1.0);
}
