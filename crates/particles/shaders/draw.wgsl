// The picture of the particles. `scene.wgsl` or `flat.wgsl` says what light and fog do with it, and `eye.wgsl` from where
// it is seen.
#include "common.wgsl"

@group(1) @binding(0) var<storage, read> particles: array<Particle>;
@group(1) @binding(1) var<storage, read> points: array<vec4f>;
@group(1) @binding(2) var<storage, read> order: array<u32>;
@group(1) @binding(3) var<uniform> eye: Eye;
@group(1) @binding(4) var<uniform> show: Show;
@group(1) @binding(5) var<uniform> kind: Kind;
@group(1) @binding(6) var<uniform> table: array<vec4f, 264>;
@group(1) @binding(7) var picture: texture_2d<f32>;
@group(1) @binding(8) var smooth_edge: sampler;

struct Seen {
    @builtin(position) clip: vec4f,
    @location(0) view: vec3f,
    @location(1) color: vec4f,
    // Two frames of a sheet, and how far the second one has come.
    @location(2) uv: vec4f,
    @location(3) corner: vec3f,
    // The way to the right and up on the particle, or the normal of a mesh.
    @location(4) right: vec3f,
    @location(5) up: vec3f,
    @location(6) glow: vec3f,
    // Where it reaches into something solid it fades over the first one. The second one is half of its size.
    @location(7) @interpolate(flat) thick: vec2f,
}

fn has(flag: u32) -> bool {
    return (kind.flags & flag) != 0u;
}

// What does not change in the life of a particle.
struct Traits {
    size: f32,
    color: vec4f,
    look: vec3f,
}
fn traits(p: Particle) -> Traits {
    var out: Traits;
    out.size = mix(kind.size.x, kind.size.y, random(p.number, kind.seed, CHANNEL_LIFE).y);
    out.look = random(p.number, kind.seed, CHANNEL_LOOK);
    let pick = random(p.number, kind.seed, CHANNEL_MOTION).z;
    if has(BETWEEN) {
        out.color = mix(table[0], table[1], pick);
    } else {
        out.color = table[min(u32(pick * f32(kind.colors)), kind.colors - 1u)];
    }
    out.color *= kind.tint;
    out.color.a *= mix(kind.alpha.x, kind.alpha.y, out.look.y);
    return out;
}
struct Now {
    color: vec4f,
    motion: vec4f,
}
fn over_life(time: f32) -> Now {
    let at = clamp(time, 0.0, 1.0) * f32(SAMPLES - 1u);
    let i = u32(at);
    let j = min(i + 1u, SAMPLES - 1u);
    let f = at - f32(i);
    return Now(mix(table[PALETTE + 2u * i], table[PALETTE + 2u * j], f),
        mix(table[PALETTE + 2u * i + 1u], table[PALETTE + 2u * j + 1u], f));
}
fn cell(frame: f32, uv: vec2f) -> vec2f {
    let i = u32(frame);
    let columns = u32(kind.sheet.x);
    return (vec2f(f32(i % columns), f32(i / columns)) + uv) / kind.sheet.xy;
}
fn frames(uv: vec2f, age: f32, life: f32, pick: f32) -> vec4f {
    let count = kind.sheet.z;
    if count <= 1.0 {
        return vec4f(uv, uv);
    }
    var at = floor(pick * count);
    if kind.play == PLAY_OVER_LIFE {
        at = clamp(age / life, 0.0, 0.9999) * count;
    } else if kind.play == PLAY_LOOP {
        at = pick * count + age * kind.sheet.w;
        at -= floor(at / count) * count;
    }
    let first = min(floor(at), count - 1.0);
    let next = select(min(first + 1.0, count - 1.0), (first + 1.0) % count, kind.play == PLAY_LOOP);
    return vec4f(cell(first, uv), cell(next, uv));
}
fn part_of_frame(age: f32, life: f32, pick: f32) -> f32 {
    if !has(SMOOTH) || kind.sheet.z <= 1.0 { return 0.0; }
    if kind.play == PLAY_OVER_LIFE { return fract(clamp(age / life, 0.0, 0.9999) * kind.sheet.z); }
    if kind.play == PLAY_LOOP { return fract(pick * kind.sheet.z + age * kind.sheet.w); }
    return 0.0;
}
fn nowhere() -> Seen {
    var out: Seen;
    out.clip = vec4f(2.0, 2.0, 2.0, 1.0);
    return out;
}
fn unit(v: vec3f, other: vec3f) -> vec3f {
    let l = length(v);
    return select(other, v / max(l, 1e-20), l > 1e-9);
}

@vertex
fn vs_quad(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> Seen {
    let offset = item(instance);
    let p = particles[kind.start + offset];
    if !exists(p) { return nowhere(); }
    if kind.draw == DRAW_RIBBON {
        return ribbon(vertex, offset, p);
    }
    let t = traits(p);
    let age = clamp(p.age - show.back, 0.0, p.life);
    let now = over_life(age / p.life);
    let center = rows_point(show.place, position_now(p, show.back, show.step));
    let size = t.size * now.motion.x;
    let corner = vec2f(f32(vertex & 1u) * 2.0 - 1.0, f32(vertex >> 1u) * 2.0 - 1.0);
    let behind = show.back * (kind.spin.x + random(p.number, kind.seed, CHANNEL_MOTION).y * (kind.spin.y - kind.spin.x));
    let angle = p.angle - select(0.0, behind * now.motion.z, (p.flags & RESTS) == 0u);
    let across = faces_eye(center);
    var right = across[0];
    var up = across[1];
    var long = vec2f(kind.aspect, 1.0) * (0.5 * size);
    if kind.draw == DRAW_STRETCHED {
        let speed = rows_turn(show.place, p.moved) / max(min(p.age, p.life) - max(p.age - show.step, 0.0), 1e-6);
        let eyeward = to_eye(center);
        // Seen from the front a streak is as short as it is wide.
        let flat = speed - eyeward * dot(speed, eyeward);
        up = unit(flat, up);
        right = unit(cross(up, eyeward), right);
        long.y = 0.5 * max(size, length(flat) * kind.by_speed);
    } else {
        if kind.draw == DRAW_HORIZONTAL {
            right = world_axis(0u);
            up = -world_axis(2u);
        } else if kind.draw == DRAW_VERTICAL {
            up = world_axis(1u);
            right = unit(cross(up, to_eye(center)), right);
        }
        let c = cos(angle);
        let s = sin(angle);
        let old = right;
        right = old * c + up * s;
        up = up * c - old * s;
    }
    var out: Seen;
    out.view = center + right * (corner.x * wide(long.x, center)) + up * (corner.y * wide(long.y, center));
    out.clip = on_screen(out.view);
    out.color = t.color * now.color;
    out.color.a *= fade_at(center);
    out.uv = frames(vec2f(corner.x, -corner.y) * 0.5 + 0.5, age, p.life, t.look.x);
    out.corner = vec3f(corner, part_of_frame(age, p.life, t.look.x));
    out.right = right;
    out.up = up;
    out.thick = vec2f(max(kind.soft * size, 1e-4), 0.5 * size);
    out.glow = lamps_at(center, vec3f(0.0));
    if out.color.a <= 0.0 || size <= 0.0 { return nowhere(); }
    return out;
}

// The number of a neighbour on a ribbon is one more or less, and so is its place.
fn neighbour(offset: u32, p: Particle, step: i32) -> Particle {
    let place = (i32(offset) + step + i32(kind.capacity)) % i32(kind.capacity);
    let other = particles[kind.start + u32(place)];
    let age = other.age - show.back;
    let fits = other.number == u32(i32(p.number) + step) && other.life > 0.0 && age >= 0.0 && age < other.life;
    if fits { return other; }
    var none = p;
    none.life = 0.0;
    return none;
}
fn ribbon(vertex: u32, offset: u32, p: Particle) -> Seen {
    let before = neighbour(offset, p, -1);
    if before.life <= 0.0 {
        return nowhere();
    }
    let a = rows_point(show.place, position_now(p, show.back, show.step));
    let b = rows_point(show.place, position_now(before, show.back, show.step));
    // Along the ribbon through both neighbours, so that two pieces have the same edge where they meet.
    var next = a;
    var last = b;
    var here = p;
    var center = a;
    if vertex > 1u {
        here = before;
        center = b;
        let far = neighbour((offset + kind.capacity - 1u) % kind.capacity, before, -1);
        if far.life > 0.0 { last = rows_point(show.place, position_now(far, show.back, show.step)); }
    } else {
        let far = neighbour(offset, p, 1);
        if far.life > 0.0 { next = rows_point(show.place, position_now(far, show.back, show.step)); }
    }
    let t = traits(here);
    let age = clamp(here.age - show.back, 0.0, here.life);
    let now = over_life(age / here.life);
    let side = f32(vertex & 1u) * 2.0 - 1.0;
    let size = t.size * now.motion.x;
    let up = unit(next - last, vec3f(0.0, 1.0, 0.0));
    let right = unit(cross(up, to_eye(center)), vec3f(1.0, 0.0, 0.0));
    var out: Seen;
    out.view = center + right * (side * wide(0.5 * size, center));
    out.clip = on_screen(out.view);
    out.color = t.color * now.color;
    out.color.a *= fade_at(center);
    let along = select(age / here.life, here.along / max(kind.tile, 1e-6), kind.tile > 0.0);
    let uv = vec2f(side * 0.5 + 0.5, along);
    out.uv = vec4f(uv, uv);
    out.corner = vec3f(side, 0.0, 0.0);
    out.right = right;
    out.up = up;
    out.thick = vec2f(max(kind.soft * size, 1e-4), 0.5 * size);
    out.glow = lamps_at(center, vec3f(0.0));
    return out;
}

// A point of the tail at an age, between the ones that were kept.
fn tail_at(offset: u32, p: Particle, head: vec4f, age: f32) -> vec3f {
    let count = kind.point_count;
    let first = kind.points + offset * count;
    let i = u32(max(age, 0.0) / kind.interval);
    let a = points[first + i % count];
    // The newest one ends at the head.
    var b = head;
    if f32(i + 1u) * kind.interval < head.w {
        b = points[first + (i + 1u) % count];
    }
    return mix(a.xyz, b.xyz, clamp((age - a.w) / max(b.w - a.w, 1e-9), 0.0, 1.0));
}
@vertex
fn vs_trail(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> Seen {
    let offset = item(instance);
    let p = particles[kind.start + offset];
    if !exists(p) { return nowhere(); }
    let clock = p.age - show.back;
    let age = min(clock, p.life);
    let head = vec4f(position_now(p, show.back, show.step), age);
    let newest = floor(age / kind.interval);
    let end = max(clock - kind.linger, 0.0);
    if end >= age {
        return nowhere();
    }
    // The first row is the head, then come the points that were kept, and the last one is where the tail ends.
    let row = vertex / 2u;
    var here = age;
    if row > 0u { here = clamp((newest - f32(row - 1u)) * kind.interval, end, age); }
    var center = head.xyz;
    if row > 0u { center = tail_at(offset, p, head, here); }
    let step = kind.interval * 0.5;
    let young = min(here + step, age);
    let old = max(here - step, end);
    var a = head.xyz;
    if young < age { a = tail_at(offset, p, head, young); }
    let b = tail_at(offset, p, head, old);
    center = rows_point(show.place, center);
    let t = traits(p);
    let now = over_life(age / p.life);
    let part = clamp((clock - here) / kind.linger, 0.0, 1.0);
    let side = f32(vertex & 1u) * 2.0 - 1.0;
    let up = unit(rows_turn(show.place, a - b), vec3f(0.0, 1.0, 0.0));
    let right = unit(cross(up, to_eye(center)), vec3f(1.0, 0.0, 0.0));
    // A dead particle has no size, but its tail still ends where it was.
    let alive = over_life(min(here / p.life, 0.9));
    var width = t.size * max(alive.motion.x, 0.0) * kind.trail_width;
    if has(TAPER) { width *= 1.0 - part; }
    var out: Seen;
    out.view = center + right * (side * wide(0.5 * width, center));
    out.clip = on_screen(out.view);
    out.color = t.color * alive.color * mix(vec4f(1.0), kind.trail_end, part);
    out.color.a *= fade_at(center);
    let uv = vec2f(side * 0.5 + 0.5, 0.5);
    out.uv = vec4f(uv, uv);
    out.corner = vec3f(side, 0.0, 0.0);
    out.right = right;
    out.up = up;
    out.thick = vec2f(max(kind.soft * width, 1e-4), 0.5 * width);
    out.glow = lamps_at(center, vec3f(0.0));
    return out;
}

struct Corner {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
}
@vertex
fn vs_mesh(in: Corner, @builtin(instance_index) instance: u32) -> Seen {
    let p = particles[kind.start + item(instance)];
    if !exists(p) { return nowhere(); }
    let t = traits(p);
    let age = clamp(p.age - show.back, 0.0, p.life);
    let now = over_life(age / p.life);
    let size = t.size * now.motion.x;
    let z = t.look.y * 2.0 - 1.0;
    let r = sqrt(max(1.0 - z * z, 0.0));
    var axis = vec3f(r * cos(t.look.z * FULL_TURN), r * sin(t.look.z * FULL_TURN), z);
    if has(FLAT) { axis = vec3f(0.0, 0.0, 1.0); }
    let center = rows_point(show.place, position_now(p, show.back, show.step));
    let shape = turned(in.position * vec3f(kind.aspect, 1.0, 1.0), axis, p.angle) * (2.0 * wide(0.5 * size, center));
    var out: Seen;
    out.view = center + rows_turn(show.place, shape);
    out.clip = on_screen(out.view);
    out.color = t.color * now.color;
    out.color.a *= fade_at(center);
    out.uv = frames(in.uv, age, p.life, t.look.x);
    out.corner = vec3f(0.0, 0.0, part_of_frame(age, p.life, t.look.x));
    out.up = rows_turn(show.place, turned(in.normal / vec3f(kind.aspect, 1.0, 1.0), axis, p.angle));
    out.thick = vec2f(max(kind.soft * size, 1e-4), 0.5 * size);
    out.glow = lamps_at(out.view, unit(out.up, vec3f(0.0, 1.0, 0.0)));
    if out.color.a <= 0.0 || size <= 0.0 { return nowhere(); }
    return out;
}

fn texel(in: Seen) -> vec4f {
    var color = textureSample(picture, smooth_edge, in.uv.xy);
    let next = textureSample(picture, smooth_edge, in.uv.zw);
    return mix(color, next, in.corner.z);
}
fn shade(in: Seen) -> vec4f {
    let t = texel(in);
    var color = in.color * t;
    var rgb = color.rgb;
    let soft = nearness(in.clip, in.view, in.thick.x);
    let a = saturate(color.a) * soft;
    if has(SOLID) && color.a < 0.5 { discard; }
    if has(LIT) {
        var normal = unit(in.up, vec3f(0.0, 0.0, 1.0));
        var shadow_side = 0.0;
        if kind.draw == DRAW_MESH {
            normal *= select(-1.0, 1.0, dot(normal, to_eye(in.view)) > 0.0);
        } else if has(SOLID) {
            normal = unit(cross(in.right, in.up), vec3f(0.0, 0.0, 1.0));
            normal *= select(-1.0, 1.0, normal.z > 0.0);
        } else {
            // A puff is round, and thick where its picture is.
            let out = clamp(length(in.corner.xy), 0.0, 1.0);
            normal = unit(in.right * in.corner.x + in.up * in.corner.y + to_eye(in.view) * (1.05 - out * out), normal);
            let l = vec2f(dot(sun_way(), in.right), -dot(sun_way(), in.up));
            shadow_side = textureSample(picture, smooth_edge, in.uv.xy + l * 0.12 / kind.sheet.xy).a * t.a;
        }
        // The light costs most, and a good part of a puff is empty.
        if a <= 0.0 && !has(PREMULTIPLIED) && !has(SOLID) { return vec4f(0.0); }
        rgb = lit_color(rgb, normal, in.view, in.glow, shadow_side, has(SOLID) || kind.draw == DRAW_MESH, in.thick.y);
    } else {
        rgb = fogged(rgb, in.view, has(ADD));
    }
    if has(SOLID) { return vec4f(rgb, 1.0); }
    if has(ADD) { return vec4f(rgb * a, 0.0); }
    if has(PREMULTIPLIED) { return vec4f(rgb * saturate(in.color.a) * soft, a); }
    return vec4f(rgb * a, a);
}
@fragment
fn fs(in: Seen) -> @location(0) vec4f {
    return aired(into_scene(shade(in), has(ADD) || has(PREMULTIPLIED)), in.view);
}
// For a lens that blurs by distance: the depth, 1, and in the alpha how much of what one sees there is this.
@fragment
fn fs_depth(in: Seen) -> @location(0) vec4f {
    let color = in.color * texel(in);
    let soft = nearness(in.clip, in.view, in.thick.x);
    let bright = max(max(color.r, color.g), color.b);
    var part = color.a;
    if has(ADD) { part = bright * color.a; }
    if has(PREMULTIPLIED) { part = max(color.a, bright * in.color.a); }
    return vec4f(in.clip.z, 1.0, 0.0, saturate(part) * soft);
}
// Between the layers of a flat world with lamps: they cover what gets light, and glow by themselves.
struct Glowing {
    @location(0) color: vec4f,
    @location(2) glow: vec4f,
}
@fragment
fn fs_lit(in: Seen) -> Glowing {
    let color = shade(in);
    return Glowing(vec4f(0.0, 0.0, 0.0, color.a), color);
}
