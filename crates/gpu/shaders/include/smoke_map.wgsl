// What a map of a light holds of everything that takes only a part of the light, such as smoke. One depth cannot say
// that, so this map holds sums, which come out the same in any order:
//   x   how much of the light is lost on the whole way, as the logarithm of what is left
//   y   that times the depth where it is lost
//   z   that times the square of the depth
// They tell where the middle of the smoke is and how thick it is. A place behind it gets what is left of the light, one
// in front of it gets all, and in between it gets darker evenly. No sample is missing, so there is no grain.
//
// A depth grows towards the light, and its zero is where most is seen, because small numbers are the exact ones.

// For something that lets the part `through` of the light pass, and is `thick` to both sides of `depth`.
fn smoke_held(through: f32, depth: f32, thick: f32) -> vec4f {
    let lost = -log(max(through, 0.005));
    return vec4f(lost, lost * depth, lost * (depth * depth + thick * thick / 3.0), 0.0);
}
// The part of the light that arrives at a depth.
fn smoke_light(held: vec4f, depth: f32) -> f32 {
    if held.x < 0.0005 {
        return 1.0;
    }
    let middle = held.y / held.x;
    // The numbers have 11 bits, and they cannot tell anything thinner than this.
    let least = middle * middle * 0.001 + 1e-7;
    let half = sqrt(3.0 * max(held.z / held.x - middle * middle, least));
    return exp(-held.x * saturate(0.5 + 0.5 * (middle - depth) / half));
}
