// The light on a material with ALBEDO, ROUGHNESS, METALLIC and so on. The
// shader's DIFFUSE, SPECULAR_LIGHT, SHADOWS and FOG constants pick the variant.
const DIFFUSE_BURLEY = 0;
const DIFFUSE_WRAP = 1;
// Of a Godot shader whose render_mode names none.
const DIFFUSE_LAMBERT = 2;

// Without it, only the sun and the fill light reach the object. Then a pixel reads
// nothing about its object, which is worth a pipeline of its own.
override EVERY_LIGHT: bool = true;

struct Surface {
    normal: vec3f,
    view: vec3f,
    n_dot_v: f32,
    f0: vec3f,
    f90: f32,
    roughness: f32,
}
struct Lit {
    diffuse: vec3f,
    specular: vec3f,
}

fn fifth(u: f32) -> f32 {
    let m = 1.0 - u;
    let m2 = m * m;
    return m2 * m2 * m;
}

fn add_light(lit: ptr<function, Lit>, s: Surface, to_light: vec3f, color: vec3f, specular: f32) {
    let n_dot_l = min(dot(s.normal, to_light), 1.0);
    let lit_side = max(n_dot_l, 0.0);
    let half_way = normalize(s.view + to_light);
    let l_dot_h = saturate(dot(to_light, half_way));
    var diffuse: f32;
    if DIFFUSE == DIFFUSE_WRAP {
        diffuse = max(0.0, (n_dot_l + s.roughness) / ((1.0 + s.roughness) * (1.0 + s.roughness))) * (1.0 / PI);
    } else if DIFFUSE == DIFFUSE_LAMBERT {
        diffuse = lit_side * (1.0 / PI);
    } else {
        let edge = 2.0 * l_dot_h * l_dot_h * s.roughness - 0.5;
        diffuse = (1.0 / PI) * (1.0 + edge * fifth(s.n_dot_v)) * (1.0 + edge * fifth(lit_side)) * lit_side;
    }
    (*lit).diffuse += color * diffuse + color * (1.0 / PI - diffuse) * BACKLIGHT;
    if SPECULAR_LIGHT && s.roughness > 0.0 {
        let n_dot_h = saturate(dot(s.normal, half_way));
        let alpha = s.roughness * s.roughness;
        let a = n_dot_h * alpha;
        let k = alpha / (1.0 - n_dot_h * n_dot_h + a * a);
        let spread = k * k * (1.0 / PI);
        let hidden = 0.5 / mix(2.0 * lit_side * s.n_dot_v, lit_side + s.n_dot_v, alpha);
        let fresnel = s.f0 + (s.f90 - s.f0) * fifth(l_dot_h);
        (*lit).specular += lit_side * spread * fresnel * hidden * color * specular;
    }
}

fn shadow_tap(at: vec3f) -> f32 {
    let p = frame.shadow_pixel;
    var sum = textureSampleCompareLevel(shadow_atlas, shadow_compare, at.xy, at.z);
    sum += textureSampleCompareLevel(shadow_atlas, shadow_compare, at.xy + vec2f(p, 0.0), at.z);
    sum += textureSampleCompareLevel(shadow_atlas, shadow_compare, at.xy - vec2f(p, 0.0), at.z);
    sum += textureSampleCompareLevel(shadow_atlas, shadow_compare, at.xy + vec2f(0.0, p), at.z);
    sum += textureSampleCompareLevel(shadow_atlas, shadow_compare, at.xy - vec2f(0.0, p), at.z);
    return sum * 0.2;
}

// Two shadow maps: a sharp one near the camera that blends into a wide one.
fn sun_shadow(normal: vec3f) -> f32 {
    let depth = -VERTEX.z;
    if depth >= frame.shadow_split.y {
        return 1.0;
    }
    let lift = normal * (1.0 - max(0.0, dot(frame.sun, -normal)));
    let far = (frame.shadow_far * vec4f(VERTEX + lift * frame.shadow_normal_bias.y, 1.0)).xyz;
    var shadow = shadow_tap(far);
    if depth < frame.shadow_split.x {
        let near = (frame.shadow_near * vec4f(VERTEX + lift * frame.shadow_normal_bias.x, 1.0)).xyz;
        shadow = mix(shadow_tap(near), shadow, smoothstep(0.0, frame.shadow_split.x, depth));
    }
    shadow = mix(shadow, 1.0, smoothstep(frame.shadow_fade.x, frame.shadow_fade.y, depth));
    return mix(1.0, shadow, frame.shadow_opacity);
}

fn lit() -> vec4f {
    let geometry_normal = normalize(NORMAL);
    // A shadow is looked up away from the front, also where the back is seen and lit.
    let front_normal = select(-geometry_normal, geometry_normal, FRONT_FACING);
    let albedo = srgb_to_linear(max(ALBEDO, vec3f(0.0)));
    let emission = srgb_to_linear(EMISSION);
    var s: Surface;
    s.normal = geometry_normal;
    s.view = VIEW;
    s.roughness = ROUGHNESS;
    s.f0 = mix(vec3f(0.16 * SPECULAR * SPECULAR), albedo, METALLIC);
    s.f90 = saturate(50.0 * s.f0.g);
    let facing = dot(s.normal, s.view);
    s.n_dot_v = max(facing, 1e-4);

    var base: Lit;
    if frame.reflection > 0.0 {
        let mirrored = mix(reflect(-s.view, s.normal), s.normal, s.roughness * s.roughness);
        let horizon = min(1.0 + dot(mirrored, s.normal), 1.0);
        let direction = mat3_from4(frame.inv_view) * mirrored;
        // The curve is meant for a cube with six levels. A small one
        // has four, so everything rougher than 0.36 reflects the last of them.
        let level = min(sqrt(s.roughness) * 5.0, f32(textureNumLevels(radiance) - 1u));
        let sky = textureSampleLevel(radiance, linear_mipmap_clamp, direction, level).rgb;
        base.specular = srgb_to_linear(sky) * horizon * horizon * frame.reflection;
    }
    var ambient = frame.ambient * AO;
    // Dark ambient light hides reflections, except on polished metal.
    let open = min(dot(ambient, vec3f(0.3, 0.59, 0.11)) * 2.0 * 4.0, 1.0);
    base.specular *= max(min((1.0 - s.roughness) * METALLIC * open * 10.0, 1.0), open);
    ambient *= albedo;

    // An approximation of how much of the surroundings the surface reflects.
    let r = s.roughness * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04);
    let a004 = min(r.x * r.x, exp2(-9.28 * saturate(facing))) * r.x + r.y;
    let env = vec2f(-1.04, 1.04) * a004 + r.zw;
    base.specular *= env.x * s.f0 + env.y * clamp(50.0 * s.f0.g, METALLIC, 1.0);

    var left = 0u;
    var mode = 0u;
    if EVERY_LIGHT {
        left = draws[DRAW].lights;
        mode = draws[DRAW].mode;
    }
    let fill = select(frame.fill_color, vec3f(0.0), (mode & 4u) != 0u);
    add_light(&base, s, frame.fill, fill, frame.fill_specular);
    while EVERY_LIGHT && left != 0u {
        let light = lights[firstTrailingBit(left)];
        left &= left - 1u;
        let ray = light.position - VERTEX;
        let distance = length(ray);
        var near = distance * light.inv_radius;
        near *= near;
        near = max(1.0 - near * near, 0.0);
        if near <= 0.0 {
            continue;
        }
        let to_light = ray / distance;
        var strength = near * near * pow(max(distance, 0.0001), -light.attenuation);
        if light.cone > -1.5 {
            let inside = max(dot(-to_light, light.direction), light.cone);
            let rim = max(0.0001, (1.0 - inside) / (1.0 - light.cone));
            strength *= 1.0 - pow(rim, light.cone_attenuation);
            if SHADOWS && light.casts_shadow > 0.0 && strength > 0.0 {
                let at = frame.spot_clip * vec4f(VERTEX + front_normal * (0.001 * distance), 1.0);
                let uv = at.xy / at.w * vec2f(0.5, -0.5) + 0.5;
                strength *= textureSampleCompareLevel(spot_depth, shadow_compare, uv, at.z / at.w + 0.00005);
            }
        }
        add_light(&base, s, to_light, light.color * strength, light.specular);
    }

    var sun: Lit;
    let shadow = select(1.0, sun_shadow(front_normal), SHADOWS);
    let direct = select(frame.sun_color, vec3f(0.0), (mode & 2u) != 0u);
    add_light(&sun, s, frame.sun, direct * shadow, frame.sun_specular);
    // Without shadows the sun is light like any other.
    if frame.shadow_split.y <= 0.0 {
        base.diffuse += sun.diffuse;
        base.specular += sun.specular;
        sun = Lit();
    }

    let body = albedo * (1.0 - METALLIC);
    var color = base.diffuse * body + base.specular + emission + ambient * (1.0 - METALLIC);
    var sunlight = sun.diffuse * body + sun.specular;
    if FOG && frame.fog > 0.0 {
        let fog = fog_at(VERTEX);
        color = mix(color, fog.rgb, fog.a);
        sunlight *= 1.0 - fog.a;
    }
    // Like Godot's compatibility renderer, add a sun with shadows after encoding to sRGB.
    return vec4f(linear_to_srgb(color) + linear_to_srgb(sunlight), ALPHA);
}
