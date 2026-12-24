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

// The lamps that reach the emitter. Without a normal the light goes through, as in smoke.
fn lamps_at(point: vec3f, normal: vec3f) -> vec3f {
    var sum = vec3f(0.0);
    if !has(LIT) {
        return sum;
    }
    var left = show.lamps;
    while left != 0u {
        let light = lights[firstTrailingBit(left)];
        left &= left - 1u;
        let ray = light.position - point;
        let distance = length(ray);
        var near = distance * light.inv_radius;
        near *= near;
        near = max(1.0 - near * near, 0.0);
        if near <= 0.0 { continue; }
        let way = ray / max(distance, 0.0001);
        // Right at a lamp a particle is not brighter than half a metre away.
        var strength = near * near * pow(max(distance, 0.5), -light.attenuation);
        if light.cone > -1.5 {
            let inside = max(dot(-way, light.direction), light.cone);
            let rim = max(0.0001, (1.0 - inside) / (1.0 - light.cone));
            strength *= 1.0 - pow(rim, light.cone_attenuation);
        }
        let facing = select(max(dot(normal, way), 0.0), 0.6, all(normal == vec3f(0.0)));
        sum += light.color * (strength * facing / PI);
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
    var base = (frame.ambient + frame.fill_color * (fill / PI) + glow) * albedo;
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
    // The scene adds the sun after encoding, and so do we.
    return linear_to_srgb(base) + linear_to_srgb(sun);
}
