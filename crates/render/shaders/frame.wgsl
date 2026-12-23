struct View {
    origin:vec3f, mode:u32,
    right:vec3f, sx:f32,
    up:vec3f, sy:f32,
    forward:vec3f, count:u32,
    sun:vec3f, focal:f32,
    near:f32, far:f32, split:f32, lights:u32,
    atlas:vec4f,
    bias:f32, normal_bias:f32, encoded:u32, padding:u32,
}
struct Part {
    center:vec3f, mesh:u32,
    rotation:vec4f,
    scale:vec3f, material:u32,
    paint:u32, damage:f32, radius:f32, enclosed:u32,
}
@group(0) @binding(0) var<uniform> frame:View;
@group(0) @binding(1) var<storage,read> parts:array<Part>;

fn project(view:View,local:vec3f)->vec4f{
    let p=view.origin+local;
    let z=dot(p,view.forward);
    let xy=vec2f(dot(p,view.right)*view.sx,dot(p,view.up)*view.sy);
    if view.split>0.0{
        return vec4f(xy,min(1.0,(view.far-z)/(view.far-view.near)),1.0);
    }
    let depth=view.near*(view.far-z)/(view.far-view.near);
    return vec4f(xy,depth,z);
}
