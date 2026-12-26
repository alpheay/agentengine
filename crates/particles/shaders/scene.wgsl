// Particles inside a scene: its light, its shadows, and its fog.
#include "include/frame.wgsl"
#include "include/air.wgsl"
#include "include/reach.wgsl"

fn fog_at(point: vec3f) -> vec4f {
    var color = frame.fog_color;
    if frame.sun_scatter > 0.001 {
        let view = normalize(point);
        color += frame.fill_color * pow(max(dot(view, frame.fill), 0.0), 8.0) * frame.sun_scatter;
        color += frame.sun_color * pow(max(dot(view, frame.sun), 0.0), 8.0) * frame.sun_scatter;
    }
    let depth = smoothstep(frame.fog_begin, frame.fog_end, length(point));
    let fog = vec4f(color, pow(depth, frame.fog_curve) * frame.fog_density);
    if AIR != 0u {
        return air_and_fog(fog, point);
    }
    return fog;
}
// Something premultiplied covers less than it shines, or nothing at all. So in air it gets that at the end.
fn late() -> bool {
    return AIR != 0u && has(PREMULTIPLIED);
}
// It takes on the light of the air only as far as it covers. The rest is light that gets weaker.
fn aired(color: vec4f, point: vec3f) -> vec4f {
    if !late() {
        return color;
    }
    let air = fog_at(point);
    if SCENE_LIGHT {
        return vec4f(color.rgb * (1.0 - air.a) + light_to_scene(air.rgb * air.a) * color.a, color.a);
    }
    // Here it blends in sRGB, but light mixes with light.
    let body = min(color.rgb / max(color.a, 1e-6), vec3f(1.0));
    let mixed = linear_to_srgb(mix(srgb_to_linear(body), air.rgb, air.a));
    return vec4f(mixed * color.a + (color.rgb - body * color.a) * (1.0 - air.a), color.a);
}
// Light that is added gets weaker in the fog. What covers takes on its colour.
fn fogged(color: vec3f, point: vec3f, adds: bool) -> vec3f {
    if frame.fog <= 0.0 || late() {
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
// The lamps in the grid, for a pixel.
fn lamps_here(point: vec3f, normal: vec3f, radius: f32) -> vec3f {
    var sum = vec3f(0.0);
    if frame.lamp_grid.w == 0u {
        return sum;
    }
    let cell = lamp_cell(point);
    for (var i = cell.x; i < cell.y; i++) {
        let index = (lamp_cells[i >> 1u] >> (16u * (i & 1u))) & 0xffffu;
        let light = lamp_light(lights[index], point, normal);
        if any(light > vec3f(0.0)) {
            sum += light * lamp_reaches_ball(index, point, radius);
        }
    }
    return sum;
}
fn sun_way() -> vec3f {
    return frame.sun;
}
// How much of `fill` smoke lets through. In a soft scene that is the light of the sun, see `soft.wgsl`, and then it shines
// the same way.
fn fill_through(point: vec3f, radius: f32) -> f32 {
    let depth = -point.z;
    if depth >= frame.shadow_split.y || dot(frame.fill, frame.sun) < 0.999 {
        return 1.0;
    }
    var light = sun_through(point + frame.sun * radius);
    light = mix(light, 1.0, smoothstep(frame.shadow_fade.x, frame.shadow_fade.y, depth));
    return mix(1.0, light, frame.shadow_opacity);
}
fn lit_color(color: vec3f, normal: vec3f, point: vec3f, glow: vec3f, inside: f32, hard: bool, radius: f32) -> vec3f {
    let albedo = srgb_to_linear(max(color, vec3f(0.0)));
    // Light wraps around a puff, and what is thick towards the sun gets less of it.
    let wrap = select(0.6, 0.0, hard);
    let facing = max((dot(normal, frame.sun) + wrap) / (1.0 + wrap), 0.0);
    var fill = max((dot(normal, frame.fill) + wrap) / (1.0 + wrap), 0.0);
    if SMOKE {
        fill *= fill_through(point, radius);
    }
    let thin = select(exp(-1.1 * inside), 1.0, hard);
    let lamps = glow + lamps_here(point, select(vec3f(0.0), normal, kind.draw == DRAW_MESH), radius);
    var base = (frame.ambient + frame.fill_color * (fill / PI) + lamps) * albedo;
    var reach = 0.0;
    // In a soft scene the sun has no light of its own, so there is nothing to look up.
    if !SMOKE || any(frame.sun_color > vec3f(0.0)) {
        reach = sun_reaches_ball(point, radius);
    }
    var sun = frame.sun_color * (facing * thin * reach / PI) * albedo;
    if frame.shadow_split.y <= 0.0 {
        base += sun;
        sun = vec3f(0.0);
    }
    if frame.fog > 0.0 && !late() {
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
    if SCENE_LIGHT {
        if !shines {
            let held = light_to_scene(srgb_to_linear(max(color.rgb, vec3f(0.0)) / max(color.a, 1e-6)));
            let covers = scene_alpha(color.a, held);
            return vec4f(held * covers, covers);
        }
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
