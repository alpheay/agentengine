// One step of all particles. A particle is a function of its number, so nothing depends on the order of the threads.
#include "common.wgsl"

struct Step {
    // The emitter at the end and at the start of the step, in the space of the simulation.
    to_x: vec4f, to_y: vec4f, to_z: vec4f,
    from_x: vec4f, from_y: vec4f, from_z: vec4f,
    // The number of the first newborn, its place, how often the ring was full, and whether anything happens at all.
    first: u32, first_slot: u32, lap: u32, runs: u32,
    by_time: u32, by_metre: u32, burst: u32, planes_used: u32,
    time_begin: f32, time_step: f32, metre_begin: f32, metre_step: f32,
    burst_at: f32, dt: f32, along: f32, along_step: f32,
    down: vec4f,
    wind: vec4f,
    // Moves the swirls. The last number is their time.
    noise: vec4f,
    // Added to all positions when the zero of the simulation moves.
    shift: vec4f,
    planes: array<vec4f, 4>,
    // From the simulation to the last picture.
    seen_x: vec4f, seen_y: vec4f, seen_z: vec4f, pad: vec4f,
}
struct Round { block: u32, step: u32, }
struct Seen {
    view: mat4x4f,
    clip: mat4x4f,
    size: vec2f, exists: u32, pad: u32,
}

@group(0) @binding(0) var<storage, read_write> particles: array<Particle>;
@group(0) @binding(1) var<storage, read_write> points: array<vec4f>;
@group(0) @binding(2) var<storage, read> steps: array<Step>;
@group(0) @binding(3) var<storage, read> kinds: array<Kind>;
@group(0) @binding(4) var<storage, read> blocks: array<vec2u>;
@group(0) @binding(5) var<storage, read> tables: array<vec4f>;
@group(0) @binding(6) var<storage, read> surfaces: array<vec4f>;
@group(0) @binding(7) var<uniform> round: Round;
@group(0) @binding(8) var<uniform> seen: Seen;
@group(0) @binding(9) var depth: texture_2d<f32>;

var<private> KIND: u32;
var<private> STEP: u32;

fn has(flag: u32) -> bool {
    return (kinds[KIND].flags & flag) != 0u;
}
// Size, speed, spin and swirl, as parts of what they are at birth.
fn motion(time: f32) -> vec4f {
    let at = clamp(time, 0.0, 1.0) * f32(SAMPLES - 1u);
    let i = u32(at);
    let row = kinds[KIND].table + PALETTE + 1u;
    return mix(tables[row + 2u * i], tables[row + 2u * min(i + 1u, SAMPLES - 1u)], at - f32(i));
}

struct Emitter {
    x: vec4f, y: vec4f, z: vec4f,
}
fn emitter(when: f32) -> Emitter {
    return Emitter(
        mix(steps[STEP].from_x, steps[STEP].to_x, when),
        mix(steps[STEP].from_y, steps[STEP].to_y, when),
        mix(steps[STEP].from_z, steps[STEP].to_z, when));
}
fn turn(e: Emitter, v: vec3f) -> vec3f {
    return vec3f(dot(e.x.xyz, v), dot(e.y.xyz, v), dot(e.z.xyz, v));
}
fn origin(e: Emitter) -> vec3f {
    return vec3f(e.x.w, e.y.w, e.z.w);
}
fn unit(v: vec3f, other: vec3f) -> vec3f {
    let l = length(v);
    return select(other, v / max(l, 1e-20), l > 1e-12);
}

// A direction up to `spread` away from another one, equally likely everywhere.
fn within(direction: vec3f, spread: f32, u: vec2f) -> vec3f {
    if has(FLAT) {
        let a = (u.x * 2.0 - 1.0) * spread;
        let d = unit(vec3f(direction.xy, 0.0), vec3f(0.0, 1.0, 0.0));
        return vec3f(d.x * cos(a) - d.y * sin(a), d.x * sin(a) + d.y * cos(a), 0.0);
    }
    let z = 1.0 - u.x * (1.0 - cos(spread));
    let r = sqrt(max(1.0 - z * z, 0.0));
    return about(direction) * vec3f(r * cos(u.y * FULL_TURN), r * sin(u.y * FULL_TURN), z);
}

struct Start {
    position: vec3f,
    way: vec3f,
}
// Where a particle appears and which way it goes, in the space of the emitter.
fn appear(number: u32) -> Start {
    let k = &kinds[KIND];
    let u = random(number, (*k).seed, CHANNEL_PLACE);
    let w = random(number, (*k).seed, CHANNEL_WAY);
    let d = (*k).direction;
    let shape = (*k).shape;
    let plane = has(FLAT);
    var out: Start;
    out.way = within(d, (*k).spread, w.xy);
    switch (*k).form {
        case 1u: {
            // Sphere
            out.way = within(vec3f(0.0, 1.0, 0.0), 0.5 * FULL_TURN, w.xy);
            let deep = select(pow(u.x, 1.0 / 3.0), sqrt(u.x), plane);
            out.position = out.way * shape.x * select(deep, 1.0, has(SHELL));
        }
        case 2u: {
            // Box
            var p = u * 2.0 - 1.0;
            if has(SHELL) {
                let area = select(shape.yzx * shape.zxy, vec3f(shape.y, shape.x, 0.0), plane);
                let pick = w.z * (area.x + area.y + area.z);
                let side = select(-1.0, 1.0, fract(w.z * 997.0) < 0.5);
                if pick < area.x { p.x = side; } else if pick < area.x + area.y { p.y = side; } else { p.z = side; }
            }
            out.position = p * shape.xyz * 0.5;
        }
        case 3u: {
            // Cone
            let r = select(sqrt(u.x), u.x * 2.0 - 1.0, plane);
            let a = r * shape.x;
            let axes = about(d);
            var side = axes * vec3f(cos(u.y * FULL_TURN), sin(u.y * FULL_TURN), 0.0);
            if plane { side = vec3f(-d.y, d.x, 0.0); }
            out.way = d * cos(a) + side * sin(a);
            out.position = side * r * shape.y + out.way * (shape.z * u.z);
        }
        case 4u: {
            // Disc. In a flat game the middle of the picture is its middle, not its edge.
            let hole = shape.y;
            let r = sqrt(mix(hole * hole, 1.0, u.x));
            var side = about(d) * vec3f(cos(u.y * FULL_TURN), sin(u.y * FULL_TURN), 0.0);
            if plane { side = vec3f(cos(u.y * FULL_TURN), sin(u.y * FULL_TURN), 0.0); }
            out.position = side * r * shape.x;
            if has(OUTWARDS) { out.way = side; }
        }
        case 5u: {
            // Line
            out.position = vec3f((u.x - 0.5) * shape.x, 0.0, 0.0);
        }
        case 6u: {
            // The surface of a mesh, from triangles that are listed as often as they are large.
            let i = (*k).surface + 3u * min(u32(u.x * f32((*k).surface_count)), (*k).surface_count - 1u);
            let a = surfaces[i].xyz;
            let b = surfaces[i + 1u].xyz;
            let c = surfaces[i + 2u].xyz;
            let s = sqrt(u.y);
            out.position = (a * (1.0 - s) + b * (s * (1.0 - u.z)) + c * (s * u.z)) * shape.x;
            out.way = within(unit(cross(b - a, c - a), d), (*k).spread, w.xy);
        }
        default: {}
    }
    out.position += (*k).offset;
    if plane {
        out.position.z = 0.0;
        out.way = unit(vec3f(out.way.xy, 0.0), vec3f(0.0, 1.0, 0.0));
    }
    return out;
}

// A newborn at the moment of its birth. `base` is a position that takes the place of the emitter's.
fn birth(number: u32, lap: u32, when: f32, away: bool, base: vec3f, taken: vec3f) -> Particle {
    let k = &kinds[KIND];
    let e = emitter(when);
    let start = appear(number);
    let traits = random(number, (*k).seed, CHANNEL_LIFE);
    let speeds = random(number, (*k).seed, CHANNEL_MOTION);
    var p: Particle;
    p.number = number;
    p.lap = lap;
    p.flags = BORN;
    p.life = mix((*k).life.x, (*k).life.y, traits.x);
    p.angle = mix((*k).angle.x, (*k).angle.y, traits.z);
    p.position = turn(e, start.position) + select(origin(e), base, away);
    let speed = mix((*k).speed.x, (*k).speed.y, speeds.x);
    p.velocity = unit(turn(e, start.way), vec3f(0.0, 1.0, 0.0)) * speed + turn(e, (*k).velocity) + taken;
    if !has(LOCAL) && steps[STEP].dt > 0.0 {
        let own = vec3f(steps[STEP].to_x.w - steps[STEP].from_x.w, steps[STEP].to_y.w - steps[STEP].from_y.w,
            steps[STEP].to_z.w - steps[STEP].from_z.w);
        p.velocity += own * ((*k).inherit / steps[STEP].dt);
    }
    p.along = steps[STEP].along + steps[STEP].along_step * when;
    return p;
}

// Two fields of smooth noise and how they rise. The pattern repeats after 1024 cells.
struct Rise {
    a: vec3f,
    b: vec3f,
}
fn rise(at: vec3f, time: f32) -> Rise {
    let cell = floor(at);
    let f = at - cell;
    let w = f * f * (3.0 - 2.0 * f);
    let dw = 6.0 * f * (1.0 - f);
    let moment = floor(time);
    let late = smoothstep(0.0, 1.0, time - moment);
    let c = vec3u(vec3i(cell)) & vec3u(1023u);
    let m = u32(i32(moment)) & 1023u;
    var out: Rise;
    for (var i = 0u; i < 8u; i++) {
        let corner = vec3u(i & 1u, (i >> 1u) & 1u, i >> 2u);
        let n = (c + corner) & vec3u(1023u);
        let place = n.x | (n.y << 10u) | (n.z << 20u);
        let now = vec3f(scramble(vec3u(place, m, 7u)) >> vec3u(8u));
        let next = vec3f(scramble(vec3u(place, (m + 1u) & 1023u, 7u)) >> vec3u(8u));
        let v = mix(now.xy, next.xy, late) * (2.0 / 16777216.0) - 1.0;
        let s = vec3f(corner);
        let share = mix(1.0 - w, w, s);
        let slope = mix(-dw, dw, s);
        let g = vec3f(slope.x * share.y * share.z, share.x * slope.y * share.z, share.x * share.y * slope.z);
        out.a += g * v.x;
        out.b += g * v.y;
    }
    return out;
}
// The motion of swirling air. It has no sources, so it gathers particles nowhere. Its length is about 1.
fn swirl(at: vec3f) -> vec3f {
    let noise = steps[STEP].noise;
    let r = rise(at * kinds[KIND].swirl_scale + noise.xyz, noise.w);
    let v = select(cross(r.a, r.b), vec3f(r.a.y, -r.a.x, 0.0), has(FLAT));
    return v * min(1.0, 1.5 / max(length(v), 1e-6));
}

struct Move {
    at: vec3f,
    velocity: vec3f,
    // What took a newborn out of the ground. It is no motion, and a streak would be drawn as long as one.
    lifted: vec3f,
    // Seconds of this step until it died.
    until: f32,
    flags: u32,
}
fn touch(m: ptr<function, Move>, before: vec3f, h: f32, plane: vec4f, radius: f32) {
    let k = &kinds[KIND];
    let d = dot(plane.xyz, (*m).at) - plane.w - radius;
    if d >= 0.0 {
        return;
    }
    if ((*m).flags & TOUCHED) == 0u {
        (*m).flags |= HIT;
    }
    (*m).flags |= TOUCHED | RESTS;
    if has(DIES) {
        let d0 = max(dot(plane.xyz, before) - plane.w - radius, 0.0);
        let part = clamp(d0 / max(d0 - d, 1e-9), 0.0, 1.0);
        (*m).at = mix(before, (*m).at, part);
        (*m).until = min((*m).until, h * part);
        (*m).flags |= DIED | KILLED;
        return;
    }
    (*m).at -= plane.xyz * d;
    if ((*m).flags & BORN) != 0u {
        (*m).lifted -= plane.xyz * min(dot(plane.xyz, before) - plane.w - radius, 0.0);
    }
    let into = dot((*m).velocity, plane.xyz);
    if into < 0.0 {
        let slide = (*m).velocity - plane.xyz * into;
        // What only lies there does not jump.
        let bounce = select((*k).bounce, 0.0, -into < 2.5 * abs((*k).gravity) * h + 0.02 * (*k).scale);
        (*m).velocity = slide * (1.0 - (*k).friction) - plane.xyz * (into * bounce);
    }
}

fn unproject(ndc: vec2f, z: f32) -> vec3f {
    let c = seen.clip;
    if c[2].w == 0.0 {
        return vec3f((ndc - c[3].xy) / vec2f(c[0].x, c[1].y), (z - c[3].z) / c[2].z);
    }
    let far = -c[3].z / (z + c[2].z);
    return vec3f((ndc + c[2].xy) * -far / vec2f(c[0].x, c[1].y), far);
}
fn seen_at(pixel: vec2i) -> vec3f {
    let at = clamp(pixel, vec2i(0), vec2i(seen.size) - 1);
    let ndc = (vec2f(at) + 0.5) / seen.size * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0);
    return unproject(ndc, textureLoad(depth, at, 0).r);
}
// The surface of the last picture where a particle is just behind it. Without one the normal is 0.
fn surface_at(at: vec3f, way: f32, radius: f32) -> vec4f {
    let q = vec4f(at, 1.0);
    let world = vec4f(dot(steps[STEP].seen_x, q), dot(steps[STEP].seen_y, q), dot(steps[STEP].seen_z, q), 1.0);
    let view = (seen.view * world).xyz;
    let clip = seen.clip * vec4f(view, 1.0);
    if clip.w <= 0.0 || any(abs(clip.xy) >= vec2f(clip.w)) {
        return vec4f(0.0);
    }
    let pixel = vec2i((clip.xy / clip.w * vec2f(0.5, -0.5) + 0.5) * seen.size);
    if textureLoad(depth, clamp(pixel, vec2i(0), vec2i(seen.size) - 1), 0).r <= 0.0 {
        return vec4f(0.0);
    }
    let there = seen_at(pixel);
    let behind = there.z - view.z;
    if behind < -radius || behind > 3.0 * way + 2.0 * radius + 0.1 {
        return vec4f(0.0);
    }
    // Of two neighbours take the one that is less far away, or an edge would give a wrong slope.
    let x0 = there - seen_at(pixel - vec2i(1, 0));
    let x1 = seen_at(pixel + vec2i(1, 0)) - there;
    let y0 = there - seen_at(pixel + vec2i(0, 1));
    let y1 = seen_at(pixel - vec2i(0, 1)) - there;
    let across = select(x1, x0, abs(x0.z) < abs(x1.z));
    let up = select(y1, y0, abs(y0.z) < abs(y1.z));
    let n = unit(cross(across, up), vec3f(0.0, 0.0, 1.0));
    // Back to the simulation. Both turns have no scale.
    let w = n * mat3x3f(seen.view[0].xyz, seen.view[1].xyz, seen.view[2].xyz);
    let normal = steps[STEP].seen_x.xyz * w.x + steps[STEP].seen_y.xyz * w.y + steps[STEP].seen_z.xyz * w.z;
    return vec4f(normal, dot(normal, at) + dot(n, there - view));
}

// Let time pass for a particle.
fn advance(p: ptr<function, Particle>, span: f32) {
    let k = &kinds[KIND];
    let left = (*p).life - (*p).age;
    let h = min(span, left);
    let now = motion(((*p).age + 0.5 * h) / (*p).life);
    let before = (*p).position;
    let e = emitter(1.0);
    var m: Move;
    m.until = h;
    m.flags = ((*p).flags & ~(EVENTS | RESTS)) | ((*p).flags & BORN) | select(0u, DIED, left <= span);

    var push = steps[STEP].down.xyz * (*k).gravity;
    for (var i = 0u; i < (*k).pull_count; i++) {
        let pull = (*k).pulls[i];
        let to = turn(e, pull.xyz) + origin(e) - before;
        let far = length(to);
        push += to / max(far, 1e-4) * ((*k).pull_strength[i] * max(1.0 - far / pull.w, 0.0));
        if far < (*k).swallow[i] {
            m.flags |= DIED | KILLED;
        }
    }
    let wind = steps[STEP].wind.xyz;
    let v0 = (*p).velocity;
    m.velocity = wind + (v0 + push * h - wind) * exp(-(*k).drag * h);
    var way = (v0 + m.velocity) * (0.5 * now.y);
    if (*k).swirl > 0.0 {
        way += swirl(before) * ((*k).swirl * now.w);
    }
    m.at = before + way * h;
    if (*k).turn != 0.0 || (*k).outwards != 0.0 {
        let axis = unit(turn(e, (*k).direction), vec3f(0.0, 1.0, 0.0));
        let axis_now = select(axis, vec3f(0.0, 0.0, 1.0), has(FLAT));
        let arm = m.at - origin(e);
        let high = axis_now * dot(arm, axis_now);
        let flat = arm - high;
        let angle = (*k).turn * h;
        m.at = origin(e) + high + turned(flat, axis_now, angle) + unit(flat, vec3f(0.0)) * ((*k).outwards * h);
        m.velocity = turned(m.velocity, axis_now, angle);
    }
    if has(COLLIDES) {
        let radius = (*k).radius * mix((*k).size.x, (*k).size.y, random((*p).number, (*k).seed, CHANNEL_LIFE).y) * now.x;
        for (var i = 0u; i < steps[STEP].planes_used; i++) {
            touch(&m, before, h, steps[STEP].planes[i], radius);
        }
        if has(DEPTH) && seen.exists != 0u {
            let plane = surface_at(m.at, length(m.at - before), radius);
            if any(plane.xyz != vec3f(0.0)) {
                touch(&m, before, h, plane, radius);
            }
        }
    }
    if has(FLAT) {
        m.at.z = before.z;
        m.velocity.z = 0.0;
    }
    let spin = mix((*k).spin.x, (*k).spin.y, random((*p).number, (*k).seed, CHANNEL_MOTION).y);
    (*p).angle += spin * now.z * h * select(1.0, 0.1, (m.flags & RESTS) != 0u);
    (*p).moved = m.at - before - m.lifted;
    (*p).position = m.at;
    (*p).velocity = m.velocity;
    (*p).flags = m.flags;
    if (m.flags & KILLED) != 0u {
        (*p).life = max((*p).age + m.until, 1e-6);
    }
    (*p).age += span;
}

// Remember where a particle was at every whole interval of its age.
fn remember(p: Particle, offset: u32, begin: f32) {
    let count = kinds[KIND].point_count;
    if count == 0u {
        return;
    }
    let first = kinds[KIND].points + offset * count;
    let interval = kinds[KIND].interval;
    let start = p.position - p.moved;
    if (p.flags & BORN) != 0u {
        points[first] = vec4f(start, 0.0);
    }
    let end = min(p.age, p.life);
    var i = u32(floor(begin / interval)) + 1u;
    for (var n = 0u; n < 3u && f32(i) * interval <= end; n++) {
        let part = (f32(i) * interval - begin) / max(end - begin, 1e-9);
        points[first + i % count] = vec4f(start + p.moved * part, f32(i) * interval);
        i++;
    }
}
fn shift_points(offset: u32) {
    let count = kinds[KIND].point_count;
    for (var i = 0u; i < count; i++) {
        points[kinds[KIND].points + offset * count + i] += vec4f(steps[STEP].shift.xyz, 0.0);
    }
}

@compute @workgroup_size(64)
fn step(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) local: u32) {
    let block = blocks[round.block + group.x];
    KIND = block.x;
    STEP = round.step + block.x;
    let capacity = kinds[KIND].capacity;
    let offset = block.y * 64u + local;
    if steps[STEP].runs == 0u || offset >= capacity {
        return;
    }
    let slot = kinds[KIND].start + offset;
    let dt = steps[STEP].dt;
    if any(steps[STEP].shift.xyz != vec3f(0.0)) {
        particles[slot].position += steps[STEP].shift.xyz;
        shift_points(offset);
    }

    var p: Particle;
    var born = false;
    var when = 0.0;
    let each = kinds[KIND].each;
    if each == 0u {
        let i = (offset + capacity - steps[STEP].first_slot) % capacity;
        let by_time = steps[STEP].by_time;
        let steady = by_time + steps[STEP].by_metre;
        if i < steady + steps[STEP].burst {
            born = true;
            if i < by_time {
                when = steps[STEP].time_begin + steps[STEP].time_step * f32(i);
            } else if i < steady {
                when = steps[STEP].metre_begin + steps[STEP].metre_step * f32(i - by_time);
            } else {
                when = steps[STEP].burst_at;
            }
            when = clamp(when, 0.0, 1.0);
            let lap = steps[STEP].lap + select(0u, 1u, steps[STEP].first_slot + i >= capacity);
            p = birth(steps[STEP].first + i, lap, when, false, vec3f(0.0), vec3f(0.0));
        }
    } else {
        // Each place belongs to one place of the parent, so it only has to look there whether something happened.
        let owner = offset / each;
        let parents = kinds[KIND].parent_capacity;
        let parent = particles[kinds[KIND].parent + owner % parents];
        let laps = kinds[KIND].laps;
        let event = kinds[KIND].event;
        if (parent.flags & event) != 0u && parent.lap % laps == owner / parents && parent.life > 0.0 {
            let seed = kinds[KIND].seed;
            if random(parent.number, seed, CHANNEL_CHANCE).x < kinds[KIND].chance {
                born = true;
                var at = parent.position;
                when = 1.0;
                if event == BORN {
                    at -= parent.moved;
                    when = 1.0 - parent.age / max(dt, 1e-9);
                } else if event == DIED {
                    when = 1.0 - (parent.age - parent.life) / max(dt, 1e-9);
                }
                when = clamp(when, 0.0, 1.0);
                let number = scramble(vec3u(parent.number, offset % each, seed)).x;
                p = birth(number, parent.lap / laps, when, true, at, parent.velocity * kinds[KIND].pass_on);
            }
        }
    }
    if born {
        advance(&p, (1.0 - when) * dt);
        remember(p, offset, 0.0);
        particles[slot] = p;
        return;
    }
    p = particles[slot];
    if p.life <= 0.0 {
        return;
    }
    if p.age >= p.life {
        particles[slot].age = p.age + dt;
        particles[slot].flags = p.flags & ~EVENTS;
        return;
    }
    p.flags &= ~EVENTS;
    let begin = p.age;
    advance(&p, dt);
    remember(p, offset, begin);
    particles[slot] = p;
}
