//! pass=compute
// The sky as rough metal sees it: a small cube whose levels blur more and more.
@group(0) @binding(0) var strip: texture_2d<f32>;
@group(0) @binding(1) var target_level: texture_storage_2d_array<rgba8unorm, write>;
@group(0) @binding(2) var raw: texture_cube<f32>;
@group(0) @binding(3) var smooth_clamp: sampler;
@group(0) @binding(4) var<uniform> rays: Rays;
@group(0) @binding(5) var raw_level: texture_2d_array<f32>;

struct Rays {
    count: u32,
    weight: f32,
    pad: vec2f,
    // Direction around the surface normal, then the level to read.
    items: array<vec4f, 128>,
}

fn linear_to_srgb(c: vec3f) -> vec3f {
    return max(vec3f(1.055) * pow(c, vec3f(0.416666667)) - vec3f(0.055), vec3f(0.0));
}
fn srgb_to_linear(c: vec3f) -> vec3f {
    return c * (c * (c * 0.305306011 + 0.682171111) + 0.012522878);
}

fn cube_direction(p: vec2f, face: u32) -> vec3f {
    switch face {
        case 0u: { return vec3f(1.0, -p.y, -p.x); }
        case 1u: { return vec3f(-1.0, -p.y, p.x); }
        case 2u: { return vec3f(p.x, 1.0, p.y); }
        case 3u: { return vec3f(p.x, -1.0, -p.y); }
        case 4u: { return vec3f(p.x, -p.y, 1.0); }
        default: { return vec3f(-p.x, -p.y, -1.0); }
    }
}

// The six faces arrive side by side.
@compute @workgroup_size(8, 8)
fn unpack(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(target_level).x;
    textureStore(target_level, id.xy, id.z, textureLoad(strip, vec2u(id.x + id.z * size, id.y), 0));
}

@compute @workgroup_size(4, 4)
fn halve(@builtin(global_invocation_id) id: vec3u) {
    let at = id.xy * 2u;
    let sum = textureLoad(raw_level, at, id.z, 0) + textureLoad(raw_level, at + vec2u(1u, 0u), id.z, 0)
        + textureLoad(raw_level, at + vec2u(0u, 1u), id.z, 0) + textureLoad(raw_level, at + vec2u(1u, 1u), id.z, 0);
    textureStore(target_level, id.xy, id.z, sum * 0.25);
}

@compute @workgroup_size(4, 4)
fn blur(@builtin(global_invocation_id) id: vec3u) {
    let size = f32(textureDimensions(target_level).x);
    let normal = normalize(cube_direction((vec2f(id.xy) + 0.5) / size * 2.0 - 1.0, id.z));
    let up = select(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 0.0, 1.0), abs(normal.z) < 0.999);
    let side = normalize(cross(up, normal));
    let frame = mat3x3f(side, cross(normal, side), normal);
    var sum = vec3f(0.0);
    for (var i = 0u; i < rays.count; i++) {
        let ray = rays.items[i];
        sum += srgb_to_linear(textureSampleLevel(raw, smooth_clamp, frame * ray.xyz, ray.w).rgb) * ray.z;
    }
    textureStore(target_level, id.xy, id.z, vec4f(linear_to_srgb(sum / rays.weight), 1.0));
}
