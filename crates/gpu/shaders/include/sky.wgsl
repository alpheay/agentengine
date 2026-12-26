// A sky draws behind everything and into the small cube that metal reflects.
#include "air.wgsl"

override AT_CUBEMAP_PASS: bool = false;
const MATERIAL: u32 = 0u;

var<private> EYEDIR: vec3f;
var<private> COLOR: vec3f;

struct SkyIn {
    @builtin(position) clip: vec4f,
    @location(0) at: vec2f,
    @location(1) @interpolate(flat) face: u32,
}

@vertex
fn vs(@builtin(vertex_index) vertex: u32, @builtin(instance_index) face: u32) -> SkyIn {
    let at = vec2f(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0);
    // Depth 0 is infinitely far away.
    return SkyIn(vec4f(at, 0.0, 1.0), at, face);
}

fn cube_direction(at: vec2f, face: u32) -> vec3f {
    let p = vec2f(at.x, -at.y);
    switch face {
        case 0u: { return vec3f(1.0, -p.y, -p.x); }
        case 1u: { return vec3f(-1.0, -p.y, p.x); }
        case 2u: { return vec3f(p.x, 1.0, p.y); }
        case 3u: { return vec3f(p.x, -1.0, -p.y); }
        case 4u: { return vec3f(p.x, -p.y, 1.0); }
        default: { return vec3f(-p.x, -p.y, -1.0); }
    }
}

@fragment
fn fs(in: SkyIn) -> @location(0) vec4f {
    if AT_CUBEMAP_PASS {
        EYEDIR = normalize(cube_direction(in.at, in.face));
    } else {
        let c = frame.clip;
        let ray = vec3f((in.at + c[2].xy - c[3].xy) / vec2f(c[0].x, c[1].y), -1.0);
        EYEDIR = normalize(mat3_from4(frame.inv_view) * ray);
    }
    sky();
    let color = max(COLOR, vec3f(0.0));
    // What metal reflects is sRGB in both ranges.
    if AT_CUBEMAP_PASS {
        return vec4f(color, 1.0);
    }
    if AIR != 0u {
        let c = frame.clip;
        // So far away that it is behind all of the air. A parallel projection looks along one direction only.
        var point = vec3f((in.at - c[3].xy) / vec2f(c[0].x, c[1].y), -1e5);
        if c[2].w != 0.0 {
            point = vec3f((in.at + c[2].xy) / vec2f(c[0].x, c[1].y) * 1e5, -1e5);
        }
        let air = air_before(point);
        return vec4f(air_grain(light_to_scene(srgb_to_linear(color) * air.a + air.rgb), in.clip.xy), 1.0);
    }
    if SCENE_LIGHT {
        return vec4f(light_to_scene(srgb_to_linear(color)), 1.0);
    }
    // The two curves are approximations and no exact inverses. The pair of them
    // turns the darkest greys of a night sky black.
    return vec4f(linear_to_srgb(srgb_to_linear(color)), 1.0);
}
