// Particles inside a scene: its light, its shadows, and its fog.
#include "include/frame.wgsl"

fn fog_at(point: vec3f) -> vec4f {
    var color = frame.fog_color;
    if frame.sun_scatter > 0.001 {
        let view = normalize(point);
        color += frame.fill_color * pow(max(dot(view, frame.fill), 0.0), 8.0) * frame.sun_scatter;
        color += frame.sun_color * pow(max(dot(view, frame.sun), 0.0), 8.0) * frame.sun_scatter;
    }
    let depth = smoothstep(frame.fog_begin, frame.fog_end, length(point));
    return vec4f(color, pow(depth, frame.fog_curve) * frame.fog_density);
}
// Light that is added gets weaker in the fog. What covers takes on its colour.
fn fogged(color: vec3f, point: vec3f, adds: bool) -> vec3f {
    if frame.fog <= 0.0 {
        return color;
    }
    let fog = fog_at(point);
    if adds {
        return color * (1.0 - fog.a);
    }
    return linear_to_srgb(mix(srgb_to_linear(color), fog.rgb, fog.a));
}

// Without a normal the light goes through, as in smoke.
fn lamp_light(light: Light, point: vec3f, normal: vec3f) -> vec3f {
    let ray = light.position - point;
    let distance = length(ray);
    var near = distance * light.inv_radius;
    near *= near;
    near = max(1.0 - near * near, 0.0);
    if near <= 0.0 {
        return vec3f(0.0);
    }
    let way = ray / max(distance, 0.0001);
    // Right at a lamp a particle is not brighter than half a metre away.
    var strength = near * near * pow(max(distance, 0.5), -light.attenuation);
    if light.cone > -1.5 {
        let inside = max(dot(-way, light.direction), light.cone);
        let rim = max(0.0001, (1.0 - inside) / (1.0 - light.cone));
        strength *= 1.0 - pow(rim, light.cone_attenuation);
    }
    let facing = select(max(dot(normal, way), 0.0), 0.6, all(normal == vec3f(0.0)));
    return light.color * (strength * facing / PI);
}
// The lamps that reach the emitter, for a scene without a grid of lamps.
fn lamps_at(point: vec3f, normal: vec3f) -> vec3f {
    var sum = vec3f(0.0);
    if !has(LIT) || frame.lamp_grid.w != 0u {
        return sum;
    }
    var left = show.lamps;
    while left != 0u {
        sum += lamp_light(lights[firstTrailingBit(left)], point, normal);
        left &= left - 1u;
    }
    return sum;
}
// What arrives of a lamp with a map in the atlas. One look is enough where nothing has a hard edge.
fn lamp_reaches(index: u32, point: vec3f) -> f32 {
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
    let lit = textureSampleCompareLevel(spot_depth, shadow_compare, texel * frame.lamp_depth.w, depth);
    return mix(1.0, lit, map.opacity);
}
// The lamps in the grid, for a pixel.
fn lamps_here(point: vec3f, normal: vec3f) -> vec3f {
    var sum = vec3f(0.0);
    if frame.lamp_grid.w == 0u {
        return sum;
    }
    let cell = lamp_cell(point);
    for (var i = cell.x; i < cell.y; i++) {
        let index = (lamp_cells[i >> 1u] >> (16u * (i & 1u))) & 0xffffu;
        let light = lamp_light(lights[index], point, normal);
        if any(light > vec3f(0.0)) {
            sum += light * lamp_reaches(index, point);
        }
    }
    return sum;
}
fn sun_way() -> vec3f {
    return frame.sun;
}
fn sun_reaches(point: vec3f) -> f32 {
    let depth = -point.z;
    if depth >= frame.shadow_split.y {
        return 1.0;
    }
    let near = depth < frame.shadow_split.x;
    let far_place = (frame.shadow_far * vec4f(point, 1.0)).xyz;
    let near_place = (frame.shadow_near * vec4f(point, 1.0)).xyz;
    let place = select(far_place, near_place, near);
    var lit = textureSampleCompareLevel(shadow_atlas, shadow_compare, place.xy, place.z);
    lit = mix(lit, 1.0, smoothstep(frame.shadow_fade.x, frame.shadow_fade.y, depth));
    return mix(1.0, lit, frame.shadow_opacity);
}
fn lit_color(color: vec3f, normal: vec3f, point: vec3f, glow: vec3f, inside: f32, hard: bool) -> vec3f {
    let albedo = srgb_to_linear(max(color, vec3f(0.0)));
    // Light wraps around a puff, and what is thick towards the sun gets less of it.
    let wrap = select(0.6, 0.0, hard);
    let facing = max((dot(normal, frame.sun) + wrap) / (1.0 + wrap), 0.0);
    let fill = max((dot(normal, frame.fill) + wrap) / (1.0 + wrap), 0.0);
    let thin = select(exp(-1.1 * inside), 1.0, hard);
    let lamps = glow + lamps_here(point, select(vec3f(0.0), normal, kind.draw == DRAW_MESH));
    var base = (frame.ambient + frame.fill_color * (fill / PI) + lamps) * albedo;
    var sun = frame.sun_color * (facing * thin * sun_reaches(point) / PI) * albedo;
    if frame.shadow_split.y <= 0.0 {
        base += sun;
        sun = vec3f(0.0);
    }
    if frame.fog > 0.0 {
        let fog = fog_at(point);
        base = mix(base, fog.rgb, fog.a);
        sun *= 1.0 - fog.a;
    }
    if SCENE_LIGHT {
        return linear_to_srgb(base + sun);
    }
    // The scene adds the sun after encoding, and so do we.
    return linear_to_srgb(base) + linear_to_srgb(sun);
}
// A color times what it covers, and that. In a scene that holds light, smoke is as bright as the light that falls on it,
// also above white, and covers what its alpha says. A flame `shines`: it may cover less than that, or nothing at all. What
// only shines adds little in light on a bright ground where in sRGB it adds a lot. So a strong one gets more, up to six
// times white, and the curve takes care of the rest. A weak one stays as faint as it is at night.
fn into_scene(color: vec4f, shines: bool) -> vec4f {
    if SCENE_LIGHT && !shines {
        let held = light_to_scene(srgb_to_linear(max(color.rgb, vec3f(0.0)) / max(color.a, 1e-6)));
        let covers = scene_alpha(color.a, held);
        return vec4f(held * covers, covers);
    }
    if SCENE_LIGHT {
        let strength = max(max(color.r, color.g), max(color.b, color.a));
        if strength <= 0.0 {
            return vec4f(0.0);
        }
        let held = light_to_scene(srgb_to_linear(max(color.rgb, vec3f(0.0)) / strength));
        let bare = 1.0 - color.a / strength;
        let amount = mix(scene_alpha(strength, held), 6.0 * strength * strength, bare);
        return vec4f(held * amount, scene_alpha(color.a, held));
    }
    return color;
}
