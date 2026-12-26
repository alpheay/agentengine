// How much of a light reaches a point in the air, where nothing has a hard edge: one look into the map is enough.
#include "frame.wgsl"
#include "smoke.wgsl"

// Of a lamp with a map in the atlas.
fn lamp_reaches(index: u32, point: vec3f) -> f32 {
    return lamp_reaches_ball(index, point, 0.0);
}
fn sun_reaches(point: vec3f) -> f32 {
    return sun_reaches_ball(point, 0.0);
}
// The same for a round particle. It does not darken itself in the map of the smoke, so it asks there from its side that
// is nearest to the light.
fn lamp_reaches_ball(index: u32, point: vec3f, radius: f32) -> f32 {
    let map = lamp_maps[index];
    if map.faces == 0u {
        return 1.0;
    }
    let here = vec4f(point, 1.0);
    var at = vec3f(dot(map.to_lamp[0], here), dot(map.to_lamp[1], here), dot(map.to_lamp[2], here));
    let face = select(0u, lamp_side(at), map.faces == 6u);
    at = lamp_face(face, at);
    let place = at.xy / at.z * map.spread * vec2f(0.5, -0.5) + 0.5;
    if at.z <= 0.0 || any(place != saturate(place)) {
        return 1.0;
    }
    let tiles = map.tiles[face >> 1u] >> (16u * (face & 1u));
    let corner = 64.0 * vec2f(vec2u(tiles, tiles >> 8u) & vec2u(255u));
    let texel = corner + clamp(place * map.size, vec2f(1.0), vec2f(map.size - 1.0));
    let depth = map.depth.x + map.depth.y / at.z + map.bias * 2.0 / 65535.0;
    var lit = textureSampleCompareLevel(spot_depth, shadow_compare, texel * frame.lamp_depth.w, depth);
    if SMOKE {
        lit *= lamp_through(map, face, place, max(at.z - radius, 0.0));
    }
    return mix(1.0, lit, map.opacity);
}
fn sun_reaches_ball(point: vec3f, radius: f32) -> f32 {
    let depth = -point.z;
    if depth >= frame.shadow_split.y {
        return 1.0;
    }
    let near = depth < frame.shadow_split.x;
    let far_place = (frame.shadow_far * vec4f(point, 1.0)).xyz;
    let near_place = (frame.shadow_near * vec4f(point, 1.0)).xyz;
    let place = select(far_place, near_place, near);
    var lit = textureSampleCompareLevel(shadow_atlas, shadow_compare, place.xy, place.z);
    if SMOKE {
        lit *= sun_through(point + frame.sun * radius);
    }
    lit = mix(lit, 1.0, smoothstep(frame.shadow_fade.x, frame.shadow_fade.y, depth));
    return mix(1.0, lit, frame.shadow_opacity);
}
