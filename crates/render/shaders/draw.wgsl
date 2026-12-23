@group(0) @binding(2) var<storage,read> visible: array<u32>;
@group(0) @binding(3) var<storage,read> lights: array<View>;
@group(1) @binding(0) var<storage,read> materials: array<vec4f>;
@group(1) @binding(1) var plates:texture_2d_array<f32>;
@group(1) @binding(2) var shadows:texture_depth_2d;
@group(1) @binding(3) var comparison:sampler_comparison;

fn rotate(q:vec4f,v:vec3f)->vec3f {
    return v + 2.0*cross(q.xyz,cross(q.xyz,v)+q.w*v);
}
struct Vertex {
    @location(0) position:vec3f,
    @location(1) normal:vec3f,
    @location(2) uv:vec2f,
    @builtin(instance_index) instance:u32,
}
struct Varying {
    @builtin(position) clip:vec4f,
    @location(0) normal:vec3f,
    @location(1) local:vec3f,
    @location(2) uv:vec2f,
    @location(3) @interpolate(flat) id:u32,
}
fn local_position(part:Part,v:Vertex)->vec3f{
    return part.center+rotate(part.rotation,part.scale*v.position);
}
@vertex fn shadow(v:Vertex)->@builtin(position) vec4f{
    return project(frame,local_position(parts[visible[v.instance]],v));
}
@vertex fn surface(v:Vertex)->Varying{
    var o:Varying;
    o.id=visible[v.instance];
    let part=parts[o.id];
    o.local=local_position(part,v);
    o.clip=project(frame,o.local);
    o.normal=rotate(part.rotation,v.normal/part.scale);
    o.uv=v.uv;
    return o;
}
fn visibility(local:vec3f,n:vec3f)->f32{
    let z=dot(frame.forward,frame.origin+local);
    for(var i=0u;i<frame.lights;i++){
        let light=lights[i];
        if z>light.split{continue;}
        let q=project(light,local+n*light.normal_bias);
        if any(abs(q.xy)>vec2f(1.0)) || q.z<0.0{continue;}
        let uv=light.atlas.xy+(q.xy*vec2f(0.5,-0.5)+0.5)*light.atlas.zw;
        // Keep the comparison filter inside this split at atlas seams.
        let pad=0.5/vec2f(textureDimensions(shadows));
        let sample_uv=clamp(uv,light.atlas.xy+pad,light.atlas.xy+light.atlas.zw-pad);
        return textureSampleCompareLevel(shadows,comparison,sample_uv,q.z+light.bias);
    }
    return 1.0;
}
fn output_color(rgb:vec3f)->vec3f{
    if frame.encoded==0u{return rgb;}
    return select(1.055*pow(max(rgb,vec3f(0)),vec3f(1.0/2.4))-0.055,rgb*12.92,rgb<=vec3f(0.0031308));
}
@fragment fn shade(v:Varying)->@location(0) vec4f{
    let part=parts[v.id];
    let m=materials[part.material];
    let albedo=unpack4x8unorm(part.paint).rgb*(1.0-0.75*part.damage);
    let n=normalize(v.normal);
    let eye=normalize(-frame.origin-v.local);
    let h=normalize(eye+frame.sun);
    let ndl=max(dot(n,frame.sun),0.0);
    let lit=visibility(v.local,n);
    let fresnel=mix(mix(vec3f(0.04),albedo,m.x),vec3f(1),pow(1.0-saturate(dot(eye,h)),5.0));
    let specular=fresnel*(m.y+2.0)*0.125*pow(saturate(dot(n,h)),m.y);
    let sky=vec3f(0.17,0.23,0.32)+vec3f(0.14,0.15,0.18)*n.y;
    let pattern=textureLoad(plates,vec2i(saturate(v.uv)*15.999),i32(part.material),0).r;
    let direct=(albedo*(1.0-m.x)+specular)*ndl*lit*vec3f(1.45,1.33,1.18);
    return vec4f(output_color((direct+albedo*(sky+m.z))*pattern),1.0);
}
@fragment fn blend(v:Varying)->@location(0) vec4f{
    let part=parts[v.id];
    let m=materials[part.material];
    let rgb=unpack4x8unorm(part.paint).rgb*(1.0+m.z);
    let alpha=m.w*select(1.0,saturate(1.0-length(v.uv-0.5)*2.0),m.z>1.0);
    return vec4f(output_color(rgb),alpha);
}
