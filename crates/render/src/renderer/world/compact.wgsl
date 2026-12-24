// A block contains 32 consecutive occurrences of the same surface. Compute a
// mask per level, scan blocks in slot order, then scatter. Even equal-depth
// surfaces keep their order regardless of which lane runs first.
struct Block { start:u32, count:u32, mesh:u32, pad:u32, slots:array<u32,32> }
struct Mesh { start:u32, count:u32, command:u32, levels:u32, output:u32, capacity:u32, draw:u32, margin:f32, limit:vec3f, bias:f32 }
struct PlaneSet { eye:vec3f, focal:f32, count:u32, parallel:u32, commands:u32, blocks:u32, planes:array<vec4f,24> }
struct Draw { indices:u32, count:u32, first:u32, base:i32, start:u32 }
struct Instance { model:array<vec4f,3>, color:vec2u, custom:vec2u, draw:u32, dest:u32, pad:vec2u }
struct Mask { bits:vec4u, starts:vec4u }
struct Sphere { center:vec3f, radius:f32, scale:f32, padding:f32 }
@group(0) @binding(0) var<storage,read> views:array<PlaneSet>;
@group(0) @binding(1) var<storage,read> blocks:array<Block>;
@group(0) @binding(2) var<storage,read> meshes:array<Mesh>;
@group(0) @binding(3) var<storage,read> bounds:array<Sphere>;
@group(0) @binding(4) var<storage,read_write> masks:array<Mask>;
@group(0) @binding(5) var<storage,read_write> draws:array<Draw>;
@group(0) @binding(6) var<storage,read> source:array<Instance>;
@group(0) @binding(7) var<storage,read_write> visible:array<Instance>;

// `Draw` in world.rs.
struct Transform { model:array<vec4f,3>, lights:u32, first_instance:u32, mode:u32, pad:u32 }
@group(0) @binding(8) var<storage,read> transforms:array<Transform>;
fn place(item: Instance) -> Instance {
    var out = item;
    let parent = transforms[item.draw].model;
    let local = mat4x4f(item.model[0],item.model[1],item.model[2],vec4f(0.,0.,0.,1.));
    out.model = array<vec4f,3>(local * parent[0], local * parent[1], local * parent[2]);
    return out;
}

// Ordinary meshes have fixed destinations. Keep their original f64-baked
// transforms until they move, then compose from immutable local data.
@compute @workgroup_size(64)
fn move_nodes(@builtin(global_invocation_id) id:vec3u) {
    if id.x >= arrayLength(&source) { return; }
    let item=source[id.x];
    if (transforms[item.draw].mode & 1u)!=0u { visible[item.dest]=place(item); }
    else { visible[item.dest]=item; }
}
var<workgroup> bits:array<atomic<u32>,4>;
@compute @workgroup_size(32)
fn classify(@builtin(workgroup_id) group:vec3u, @builtin(local_invocation_index) lane:u32) {
    let block=blocks[group.x];
    let mesh=meshes[block.mesh];
    if lane<block.count {
        let b=bounds[blocks[group.x].slots[lane]];
        let r=transforms[mesh.draw].model;
        let pos=vec4f(b.center,1.0);
        let center=vec3f(dot(r[0],pos),dot(r[1],pos),dot(r[2],pos));
        let m=transpose(mat3x3f(r[0].xyz,r[1].xyz,r[2].xyz));
        let scale=max(length(m[0]),max(length(m[1]),length(m[2])));
        let radius=(b.radius+mesh.margin)*b.scale;
        var inside=true;
        var near=1e9;
        if views[group.y].parallel==2u {
            // Lamps: the planes are balls, and one of them has to reach the part.
            for(var i=0u;i<views[group.y].count;i++){
                let ball=views[group.y].planes[i];
                near=min(near,select(1e9,length(ball.xyz-center)-radius*scale,length(ball.xyz-center)<ball.w+radius*scale));
            }
            inside=near<1e9 || views[group.y].count==0u;
            near=select(near,0.,views[group.y].count==0u);
        } else {
            for(var i=0u;i<views[group.y].count;i++){
                let plane=views[group.y].planes[i];
                if dot(center,plane.xyz)>plane.w+radius*scale {inside=false; break;}
            }
        }
        if inside {
            let v=views[group.y];
            let away=select(length(v.eye-center)-radius*scale,near,v.parallel==2u);
            let distance=select(max(0.001,away),1.,v.parallel==1u);
            let px=b.scale*mesh.bias*scale*v.focal/distance;
            let lod=dot(vec3u(vec3f(px)<mesh.limit),vec3u(1u));
            atomicOr(&bits[lod],1u<<lane);
        }
    }
    workgroupBarrier();
    if lane==0u {masks[group.x+group.y*views[group.y].blocks].bits=vec4u(atomicLoad(&bits[0]),atomicLoad(&bits[1]),atomicLoad(&bits[2]),atomicLoad(&bits[3]));}
}
@compute @workgroup_size(32)
fn offsets(@builtin(global_invocation_id) id:vec3u) {
    if id.x>=arrayLength(&meshes){return;}
    let mesh=meshes[id.x];
    let start=mesh.start+id.y*views[id.y].blocks;
    var counts=vec4u(0);
    for(var i=0u;i<mesh.count;i++){
        masks[start+i].starts=counts;
        counts+=countOneBits(masks[start+i].bits);
    }
    var base=mesh.output+id.y*mesh.capacity;
    for(var i=0u;i<mesh.levels;i++){
        let cmd=mesh.command+id.y*views[id.y].commands+i;
        draws[cmd].start=base;
        draws[cmd].count=counts[i];
        base+=counts[i];
    }
}
@compute @workgroup_size(32)
fn scatter(@builtin(workgroup_id) group:vec3u,@builtin(local_invocation_index) lane:u32){
    let block=blocks[group.x];
    let mesh=meshes[block.mesh];
    let mask=masks[group.x+group.y*views[group.y].blocks];
    let bit=1u<<lane;
    for(var level=0u;level<mesh.levels;level++){
        let flags=mask.bits[level];
        if (flags&bit)!=0u{
            let cmd=mesh.command+group.y*views[group.y].commands+level;
            let at=draws[cmd].start+mask.starts[level]+countOneBits(flags&(bit-1u));
            var item=source[blocks[group.x].slots[lane]];
            item.draw=mesh.draw;
            visible[at]=place(item);
        }
    }
}
