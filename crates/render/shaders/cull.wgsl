struct Draw {
    indices:u32, count:u32, first:u32, base:i32, start:u32,
}
struct Mesh { first:u32, end:u32, blended:u32, reserved:u32 }
@group(0) @binding(2) var<storage,read_write> visible:array<u32>;
@group(0) @binding(3) var<storage,read_write> draws:array<Draw>;
@group(0) @binding(4) var<storage,read> meshes:array<Mesh>;
@group(0) @binding(5) var<storage,read> limits:array<f32>;

@group(0) @binding(6) var<storage,read> order:array<u32>;
fn select_bin(id:u32)->u32 {
    let part=parts[id];
    if part.mesh==0xffffffffu || (frame.mode>=3u && part.enclosed!=0u){return 0xffffffffu;}
    let mesh=meshes[part.mesh];
    let light=frame.split>0.0;
    if light && mesh.blended!=0u{return 0xffffffffu;}
    let p=part.center+frame.origin;
    let z=dot(p,frame.forward);
    if frame.mode>0u {
        let pos=abs(vec2f(dot(p,frame.right),dot(p,frame.up)));
        let s=vec2f(frame.sx,frame.sy);
        let edge=select(vec2f(z)+part.radius*sqrt(1.0+s*s),vec2f(1.0)+part.radius*s,light);
        // Pancake casters nearer than the light's near plane.
        if (!light && z+part.radius<frame.near) || z-part.radius>frame.far || any(pos*s>edge){return 0xffffffffu;}
    }
    var bucket=mesh.first;
    if frame.mode>=2u {
        let pixels=select(frame.focal/max(length(p),0.01),frame.focal,light);
        while bucket+1u<mesh.end && pixels<limits[bucket]{bucket++;}
    }
    return bucket;
}

// One workgroup per command, with a stable prefix across successive tiles.
// Opaque ties keep source order. Glass arrives in descending camera depth.
// DXC on WARP lost slots after the first tile with a multiword prefix.
// A single word gives all 32 lanes the same count without a reduction.
var<workgroup> mask:atomic<u32>;
@compute @workgroup_size(32)
fn cull(@builtin(workgroup_id) group:vec3u,@builtin(local_invocation_index) lane:u32){
    let cmd=group.x;
    let base=order[cmd*2u];
    let n=order[cmd*2u+1u];
    let bit=1u<<lane;
    var count=0u;
    for(var i=0u;i<n;i+=32u){
        if lane==0u{atomicStore(&mask,0u);}
        workgroupBarrier();
        var id=0xffffffffu;
        if i+lane<n {
            let slot=order[base+i+lane];
            if select_bin(slot)==cmd {id=slot;atomicOr(&mask,bit);}
        }
        workgroupBarrier();
        let flags=atomicLoad(&mask);
        let rank=countOneBits(flags&(bit-1u));
        if id!=0xffffffffu {visible[draws[cmd].start+count+rank]=id;}
        count+=countOneBits(flags);
        workgroupBarrier();
    }
    if lane==0u{draws[cmd].count=count;}
}

// Metal processes four words per tile to reduce the number of barriers on large ships.
var<workgroup> wide_mask:array<atomic<u32>,4>;
@compute @workgroup_size(128)
fn cull_metal(@builtin(workgroup_id) group:vec3u,@builtin(local_invocation_index) lane:u32){
    let cmd=group.x;
    let base=order[cmd*2u];
    let n=order[cmd*2u+1u];
    let word=lane/32u;
    let bit=1u<<(lane%32u);
    var count=0u;
    for(var i=0u;i<n;i+=128u){
        if lane<4u{atomicStore(&wide_mask[lane],0u);}
        workgroupBarrier();
        var id=0xffffffffu;
        if i+lane<n {
            let slot=order[base+i+lane];
            if select_bin(slot)==cmd {id=slot;atomicOr(&wide_mask[word],bit);}
        }
        workgroupBarrier();
        var rank=0u;
        var total=0u;
        for(var k=0u;k<4u;k++){
            let flags=atomicLoad(&wide_mask[k]);
            total+=countOneBits(flags);
            if k<word{rank+=countOneBits(flags);}
            if k==word{rank+=countOneBits(flags&(bit-1u));}
        }
        if id!=0xffffffffu {visible[draws[cmd].start+count+rank]=id;}
        count+=total;
        workgroupBarrier();
    }
    if lane==0u{draws[cmd].count=count;}
}
