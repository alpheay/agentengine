// Air that one can see. It takes away a part of the light behind it, and throws that of the sun and the lamps to the eye.
//
// `air.wgsl` has worked out both for a grid in front of the camera, from the eye up to each place. Every surface, the sky
// and the particles look up their own place there, so nothing needs a second pass. The grid ends somewhere. From there on
// a formula goes on without shadows, so what is far away and the sky behind it fade into the same color.
#include "frame.wgsl"

// 1 in a picture with air. 2 is for something that only adds its light: the air before it is in the picture already.
override AIR: u32 = 0u;

// For the way from the eye to each place: the mean color of the air on it, and how thick it is. The part of the light
// that is left is exp(-thickness). Both are smooth along the way, where a sum of light would bend at every slice.
@group(2) @binding(5) var air_seen: texture_3d<f32>;

// Between 0 at the eye and 1 at the end of the grid. The slices get thicker with the distance.
fn air_slice(depth: f32) -> f32 {
    return log2(1.0 + depth * frame.air.depth.x) * frame.air.depth.y;
}
fn air_depth(slice: f32) -> f32 {
    return (exp2(slice / frame.air.depth.y) - 1.0) / frame.air.depth.x;
}

// How much of the light goes on in a direction, `turned` being the cosine between that and its own (Henyey and
// Greenstein, 1941). The sum over all directions is 1.
fn air_phase(turned: f32) -> f32 {
    let g = frame.air.scatter;
    let part = 1.0 + g * g - 2.0 * g * turned;
    return (1.0 - g * g) / (4.0 * PI * part * sqrt(part));
}

// Compared to the air at the ground. `height` is above that.
fn air_thinner(height: f32) -> f32 {
    return exp(-max(height, 0.0) * frame.air.thinner);
}
// The sum of `air_thinner` from the ground up to a height.
fn air_column(height: f32) -> f32 {
    return select((1.0 - air_thinner(height)) / max(frame.air.thinner, 1e-9), height, height < 0.0);
}
// The mean of `air_thinner` between two heights.
fn air_between(a: f32, b: f32) -> f32 {
    if abs(b - a) * frame.air.thinner < 0.02 {
        return air_thinner(0.5 * (a + b));
    }
    return (air_column(b) - air_column(a)) / (b - a);
}
// Above the ground of the air, of a point in view space.
fn air_height(point: vec3f) -> f32 {
    return dot(vec3f(frame.inv_view[0].y, frame.inv_view[1].y, frame.inv_view[2].y), point) + frame.air.height;
}

// The light that thick air has at the end if nothing casts a shadow. `way` leads from the eye into the picture.
fn air_open(way: vec3f) -> vec3f {
    return frame.air.color * (frame.ambient + frame.air.sun * air_phase(dot(way, frame.air.sun_way)));
}

// The light of the air between the eye and a point in view space, and the part of the light behind that gets through.
fn air_before(place: vec3f) -> vec4f {
    let c = frame.clip;
    // The old fog hides all that is behind its end, and so the air there too. Without this the sky, which has no fog, would
    // have more air before it than the land that vanishes in front of it.
    var point = place;
    let reach = frame.air.depth.w;
    if c[2].w == 0.0 {
        point.z = max(point.z, -reach);
    } else {
        point *= min(1.0, reach / max(length(point), 1e-6));
    }
    let depth = -point.z;
    let end = frame.air.depth.z;
    let at = vec2f(c[0].x, c[1].y) * point.xy + c[2].xy * point.z + c[3].xy;
    let picture = at * vec2f(1.0, -1.0) / (c[2].w * point.z + c[3].w) * 0.5 + 0.5;
    // The outermost texels lie on the sides of the grid.
    let size = vec3f(textureDimensions(air_seen));
    let texel = (vec3f(picture, air_slice(clamp(depth, 0.0, end))) * (size - 1.0) + 0.5) / size;
    let held = textureSampleLevel(air_seen, linear_clamp, texel, 0.0);
    var left = exp(-held.a);
    var light = held.rgb * (1.0 - left);
    if depth > end && frame.air.density > 0.0 {
        // A parallel projection has an eye for each pixel.
        let eye = select(vec3f(0.0), vec3f(point.xy, 0.0), c[2].w == 0.0);
        let start = mix(eye, point, end / depth);
        let way = point - start;
        let long = length(way);
        let more = exp(-frame.air.density * long * air_between(air_height(start), air_height(point)));
        light += air_open(way / long) * (left * (1.0 - more));
        left *= more;
    }
    if !SCENE_LIGHT {
        // In the range of the display nothing is brighter than white. So a strong beam ends there, in its own color.
        let most = max(max(light.r, light.g), max(light.b, 1e-6));
        light *= soft_end(vec3f(most)).x / most;
    }
    return vec4f(light, left);
}

// Air makes wide and dark gradients, where one can see the steps from one of the 256 values to the next. A pattern as
// strong as half a step hides them. It stands still ("interleaved gradient noise", Jimenez, 2014).
fn air_grain(held: vec3f, at: vec2f) -> vec3f {
    let grain = fract(52.9829189 * fract(dot(floor(at), vec2f(0.06711056, 0.00583715)))) - 0.5;
    if SCENE_LIGHT {
        // About as wide as a step in sRGB is there.
        return max(held + sqrt(max(held, vec3f(0.0))) * (grain * 2.0 / 255.0), vec3f(0.0));
    }
    return held + grain / 255.0;
}

// Fog with the air before it, again as a color and how much it covers.
fn air_and_fog(fog: vec4f, point: vec3f) -> vec4f {
    let air = air_before(point);
    let left = (1.0 - fog.a) * air.a;
    var light = fog.rgb * (fog.a * air.a);
    if AIR == 1u {
        light += air.rgb;
    }
    return vec4f(light / max(1.0 - left, 1e-6), 1.0 - left);
}
