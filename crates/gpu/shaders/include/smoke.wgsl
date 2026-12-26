// The shadow of smoke and of other particles, from the maps that a guest of the scene has drawn. They lie beside those of
// the solid things, with half of the texels along each side, and are soft by themselves: one look is enough.
#include "frame.wgsl"
#include "smoke_map.wgsl"

// Only the pipelines of a picture with `Environment::guest_shadows` look for it.
override SMOKE: bool = false;

@group(2) @binding(6) var sun_smoke: texture_2d<f32>;
@group(2) @binding(7) var lamp_smoke: texture_2d<f32>;

fn sun_smoke_in(place: mat4x4f, point: vec3f) -> f32 {
    let at = place * vec4f(point, 1.0);
    // The zero is the depth of the camera.
    return smoke_light(textureSampleLevel(sun_smoke, linear_clamp, at.xy, 0.0), at.z - place[3].z);
}
// How much of the sun gets through to a point in view space.
fn sun_through(point: vec3f) -> f32 {
    let depth = -point.z;
    if (frame.smoke & 1u) == 0u || depth >= frame.shadow_split.y {
        return 1.0;
    }
    let single = frame.shadow_split.x <= 0.0;
    let over = select(smoothstep(frame.shadow_split.x * 0.8, frame.shadow_split.x, depth), 1.0, single);
    var light = 1.0;
    if over > 0.0 {
        light = sun_smoke_in(frame.shadow_far, point);
    }
    if over < 1.0 {
        light = mix(sun_smoke_in(frame.shadow_near, point), light, over);
    }
    return light;
}
// The same for a lamp in the atlas. `picture` is the place in the map of the face, from 0 to 1, and `along` the distance
// from the lamp along the axis of the face.
fn lamp_through(map: LampMap, face: u32, picture: vec2f, along: f32) -> f32 {
    if (map.smoke >> face & 1u) == 0u {
        return 1.0;
    }
    let tiles = map.tiles[face >> 1u] >> (16u * (face & 1u));
    let corner = 64.0 * vec2f(vec2u(tiles, tiles >> 8u) & vec2u(255u));
    let held = textureSampleLevel(lamp_smoke, linear_clamp, (corner + picture * map.size) * frame.lamp_depth.w, 0.0);
    return mix(1.0, smoke_light(held, 0.5 + along * map.depth.x / map.depth.y), f32(map.smoke >> 8u) / 255.0);
}
// And for the one spotlight that has a map of its own. `at` is the place in its clip space.
fn spot_through(at: vec4f, inv_radius: f32) -> f32 {
    if (frame.smoke & 2u) == 0u {
        return 1.0;
    }
    let picture = at.xy / at.w * vec2f(0.5, -0.5) + 0.5;
    return smoke_light(textureSampleLevel(lamp_smoke, linear_clamp, picture, 0.0), 0.5 - at.w * inv_radius);
}
