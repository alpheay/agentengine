// Lamps: how far their light comes in every direction, how bright each pixel is, and the picture from both.
override LINEAR: bool = false;

struct Frame {
    size: vec2f,
    side: f32,
    unused: f32,
    ambient: vec4f,
    // w: how many rows the map of shadows has.
    paste: vec4f,
}
// All in pixels of the picture, with Y down.
struct Lamp {
    center: vec2f,
    radius: f32,
    falloff: f32,
    // Linear.
    color: vec3f,
    height: f32,
    // The direction of a cone, half of its angle, and where its soft edge begins.
    way: vec2f,
    outer: f32,
    inner: f32,
    size: f32,
    depth: f32,
    // Of the map of shadows, or less than 0.
    row: f32,
    unused: f32,
}
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> lamps: array<Lamp>;
@group(0) @binding(2) var normals: texture_2d<f32>;
@group(0) @binding(3) var reach: texture_depth_2d;

const COLUMNS = 2048.0;
const PI = 3.14159265;

// A border of something solid, seen from a lamp in the middle.
struct Edge {
    @location(0) a: vec2f,
    @location(1) b: vec2f,
    @location(2) row: f32,
    @location(3) radius: f32,
}
struct Seen {
    @builtin(position) position: vec4f,
    @location(0) angle: f32,
    @location(1) @interpolate(flat) line: vec4f,
    @location(2) @interpolate(flat) radius: f32,
}
@vertex
fn shadow(e: Edge, @builtin(vertex_index) index: u32) -> Seen {
    var from_angle = atan2(e.a.y, e.a.x);
    var to_angle = atan2(e.b.y, e.b.x);
    if from_angle > to_angle {
        let other = from_angle;
        from_angle = to_angle;
        to_angle = other;
    }
    if to_angle - from_angle > PI {
        // It goes through the angle where the row begins and ends.
        let other = from_angle + 2 * PI;
        from_angle = to_angle;
        to_angle = other;
    }
    // A bit more, so that nothing shines through between two edges.
    let more = PI / COLUMNS;
    let corner = index % 6u;
    let right = corner == 1u || corner == 2u || corner == 4u;
    let low = corner == 2u || corner == 4u || corner == 5u;
    // The second quad is the part behind the end of the row.
    let angle = select(from_angle - more, to_angle + more, right) - select(0.0, 2 * PI, index >= 6u);
    let y = (e.row + select(0.0, 1.0, low)) / frame.paste.w;
    var out: Seen;
    out.position = vec4f(angle / PI, 1 - 2 * y, 0, 1);
    out.angle = angle;
    out.line = vec4f(e.a, e.b);
    out.radius = e.radius;
    return out;
}
@fragment
fn shadow_depth(v: Seen) -> @builtin(frag_depth) f32 {
    let way = vec2f(cos(v.angle), sin(v.angle));
    let line = v.line.zw - v.line.xy;
    let across = way.x * line.y - way.y * line.x;
    let far = max(length(v.line.xy), length(v.line.zw));
    let hit = (v.line.x * line.y - v.line.y * line.x) / select(across, 1e-6, abs(across) < 1e-6);
    return clamp(select(far, hit, hit > 0 && hit < far) / v.radius, 0, 1);
}

struct Shine {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) lamp: u32,
}
@vertex
fn lamp(@builtin(vertex_index) index: u32, @builtin(instance_index) number: u32) -> Shine {
    let l = lamps[number];
    let corner = vec2f(f32(index & 1u), f32(index >> 1u)) * 2 - 1;
    var out: Shine;
    out.position = vec4f((l.center + corner * l.radius) / frame.size * vec2f(2, -2) + vec2f(-1, 1), 0, 1);
    out.lamp = number;
    return out;
}

// How much light comes along one column to a distance, both as parts of the radius.
fn passes(column: f32, row: i32, far: f32, depth: f32, soft: f32) -> f32 {
    let x = i32(column + COLUMNS) & (i32(COLUMNS) - 1);
    let front = textureLoad(reach, vec2i(x, row), 0);
    if far <= front { return 1.0; }
    var end = textureLoad(reach, vec2i(x, row + 1), 0);
    // A lamp within something solid: its own walls do not stop it.
    if end < front { end = 1.0; }
    // The light fades within what stops it, and never comes out at the other side.
    let into = 1 - (far - front) / max(depth, soft);
    return clamp(into, 0, 1) * clamp((end - far) / soft + 1, 0, 1);
}

@fragment
fn shine(v: Shine) -> @location(0) vec4f {
    let l = lamps[v.lamp];
    let pixel = v.position.xy;
    let way = pixel - l.center;
    let far = length(way);
    if far >= l.radius { discard; }
    let part = far / l.radius;
    var light = pow(1 - part * part, l.falloff);
    let direction = way / max(far, 1e-4);
    if l.outer < PI {
        light *= smoothstep(l.outer, l.inner, acos(clamp(dot(direction, l.way), -1, 1)));
    }
    if light <= 0 { discard; }

    let surface = textureLoad(normals, vec2i(pixel), 0);
    if surface.a > 0 {
        // What is flat is as bright as without this, and a slope to the lamp is brighter.
        let slope = (surface.xy * 2 - surface.a) / surface.a;
        let n = vec3f(slope, sqrt(max(1 - dot(slope, slope), 0)));
        let to_lamp = normalize(vec3f(-way, l.height));
        light *= max(1 + dot(n, to_lamp) - to_lamp.z, 0);
    }

    let free = select(0.0, surface.z / max(surface.a, 1e-4), surface.a > 0);
    if l.row >= 0 && free < 0.99 {
        let row = i32(l.row);
        let column = (atan2(way.y, way.x) / (2 * PI) + 0.5) * COLUMNS - 0.5;
        // About one pixel.
        let soft = 1.0 / l.radius;
        let columns_of = COLUMNS / (2 * PI) / max(far, 1.0);
        // How far away is what stands before this pixel? The further, the softer its shadow.
        let widest = clamp(l.size * columns_of, 1, 160);
        var front = 0.0;
        var count = 0.0;
        for (var i = -3; i <= 3; i++) {
            let x = i32(round(column + f32(i) / 3 * widest) + COLUMNS) & (i32(COLUMNS) - 1);
            let there = textureLoad(reach, vec2i(x, row), 0);
            if there < part {
                front += there;
                count += 1;
            }
        }
        if count > 0 {
            front /= count;
            let width = clamp(widest * (part - front) / max(front, 0.02), max(columns_of, 1), 160);
            // Steps of the same width with parts of a step at both ends, so the edge is even.
            const STEPS = 12;
            let step = max(width / f32(STEPS), 1);
            let first = column - width * 0.5;
            var sum = 0.0;
            var weights = 0.0;
            let start = floor(first / step) * step;
            for (var i = 0; i <= STEPS + 1; i++) {
                let at = start + f32(i) * step;
                let weight = clamp(min(at + step, first + width) - max(at, first), 0, step);
                if weight > 0 {
                    sum += passes(floor(at + 0.5), row, part, l.depth / l.radius, soft) * weight;
                    weights += weight;
                }
            }
            light *= mix(sum / max(weights, 1e-4), 1.0, free);
        }
    }
    return vec4f(l.color * light, 0);
}

@group(0) @binding(4) var colors: texture_2d<f32>;
@group(0) @binding(5) var glow: texture_2d<f32>;
@group(0) @binding(6) var light: texture_2d<f32>;

@vertex
fn all(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    return vec4f(f32(index & 1u) * 4 - 1, f32(index >> 1u) * 4 - 1, 0, 1);
}
@fragment
fn finish(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let at = vec2i(position.xy);
    let color = textureLoad(colors, at, 0);
    let bright = frame.ambient.rgb + textureLoad(light, at, 0).rgb;
    // Light is linear and the colours are not. This is the same as making them linear and back.
    let factor = pow(bright, vec3f(1 / 2.2));
    var out = color.rgb * factor;
    // Less than one step of a colour, so that a dark gradient has no bands. Nothing where there is no gradient.
    let noise = fract(52.9829189 * fract(dot(floor(position.xy), vec2f(0.06711056, 0.00583715)))) - 0.5;
    out += noise / 255 * clamp(abs(factor - 1) * 64, vec3f(0), vec3f(1)) * step(vec3f(0.002), out);
    out += textureLoad(glow, at, 0).rgb;
    if LINEAR && color.a > 0 {
        let c = max(out / color.a, vec3f(0));
        out = select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045)) * color.a;
    }
    return vec4f(out, color.a);
}
