//! Models whose materials are more than a color: holes, glass, both sides and lights of their own.
use super::*;

/// An upright square of 2 x 2 metres that faces the camera. The left half of its image has no alpha.
pub(super) fn square(material: serde_json::Value) -> (String, Vec<u8>) {
    let mut data: Vec<u8> = Vec::new();
    let points = [[-1f32, 0., 0.], [1., 0., 0.], [1., 2., 0.], [-1., 2., 0.]];
    data.extend(points.iter().flatten().flat_map(|number| number.to_le_bytes()));
    data.extend([[0f32, 1.], [1., 1.], [1., 0.], [0., 0.]].iter().flatten().flat_map(|number| number.to_le_bytes()));
    data.extend([0u16, 1, 2, 0, 2, 3].iter().flat_map(|corner| corner.to_le_bytes()));
    let text = json!({
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"name": "square", "mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "TEXCOORD_0": 1}, "indices": 2, "material": 0}]}],
        "materials": [material], "textures": [{"source": 0}], "images": [{"uri": "leaf.png"}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "min": [-1, 0, 0], "max": [1, 2, 0]},
            {"bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC2"},
            {"bufferView": 2, "componentType": 5123, "count": 6, "type": "SCALAR"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 48}, {"buffer": 0, "byteOffset": 48, "byteLength": 32},
            {"buffer": 0, "byteOffset": 80, "byteLength": 12}
        ],
        "buffers": [{"byteLength": data.len(), "uri": "square.bin"}],
    });
    (text.to_string(), data)
}

#[test]
fn holes_glass_and_both_sides_have_the_same_light_as_all_else() {
    let folder = tempfile::tempdir().unwrap();
    let leaf = [200, 90, 60];
    let rgba: Vec<u8> =
        (0..16 * 16).flat_map(|i| [leaf[0], leaf[1], leaf[2], if i % 16 < 8 { 0 } else { 255 }]).collect();
    let mut image = Vec::new();
    Pixels { width: 16, height: 16, rgba }.write_png(folder.path().join("leaf.png")).unwrap();
    std::io::Read::read_to_end(&mut std::fs::File::open(folder.path().join("leaf.png")).unwrap(), &mut image).unwrap();
    write(folder.path(), "models/leaf.png", image);
    let mut scene = String::from(
        "[entities.sky]\nsky = { mood = \"day\", sun = [200, 35] }\n[entities.eye]\nat = [0, 3, 24]\n\
         camera = { fov = 20 }\n[entities.ground]\nat = [0, 0, 0]\nmesh.plane.size = [30, 30]\n",
    );
    let looks = [
        ("solid", json!({})),
        ("mask", json!({"alphaMode": "MASK"})),
        ("blend", json!({"alphaMode": "BLEND"})),
        ("both", json!({"doubleSided": true})),
        ("lamp", json!({"emissiveFactor": [0, 0, 1], "emissiveTexture": {"index": 0}})),
    ];
    for (i, (name, more)) in looks.iter().enumerate() {
        let mut material = json!({"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicFactor": 0}});
        material.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let (text, data) = square(material);
        write(folder.path(), &format!("models/{name}.gltf"), text);
        write(folder.path(), "models/square.bin", data);
        let x = i as f32 * 2.6 - 5.2;
        scene += &format!("[entities.{name}]\nat = [{x}, 0.1, 0]\nmesh.model.file = \"models/{name}.gltf\"\n");
        scene += &format!("[entities.{name}-figure]\nat = [{x}, 3.1, 0]\nanimator.model = \"{name}\"\n");
    }
    write(folder.path(), "scenes/main.toml", scene);
    let mut host = host(folder.path());
    step(&mut host, 1);
    // In the middle of the left and of the right half of each square, still and with bones.
    let mut look = |name: &str| {
        let picture = host.take(&with(&[])).unwrap();
        keep(&picture, &format!("leaves-{name}"));
        [195, 100].map(|y| {
            [0, 1, 2, 3, 4].map(|i| {
                [-16, 16].map(|side| {
                    let at = (y * 480 + 74 + i * 83 + side) as usize * 4;
                    [0, 1, 2].map(|c| i32::from(picture.rgba[at + c]))
                })
            })
        })
    };
    let day = look("day");
    let far = |a: [i32; 3], b: [i32; 3]| (0..3).map(|c| (a[c] - b[c]).abs()).max().unwrap();
    // The picture is a little darker towards its corners. The sun is worth more than that, see below.
    for [solid, mask, blend, both, lamp] in day {
        for other in [mask, blend, both] {
            assert!(far(other[1], solid[1]) <= 20, "{day:?}");
        }
        assert!(far(solid[0], solid[1]) <= 20 && far(both[0], both[1]) <= 20, "{day:?}");
        assert!(far(mask[0], solid[0]) > 40 && far(blend[0], mask[0]) <= 12, "the sky is behind the holes: {day:?}");
        assert!(lamp[1][2] > solid[1][2] + 15 && (lamp[1][0] - solid[1][0]).abs() <= 20, "{day:?}");
    }
    assert_eq!(faults(&host), Vec::<String>::new());
    let sky = host.session.state.game.world.find("sky").unwrap();
    host.session.state.game.world.get_mut::<Sky>(sky).unwrap().sun_energy = 0.;
    step(&mut host, 1);
    let picture = host.take(&with(&[])).unwrap();
    keep(&picture, "leaves-night");
    for (y, row) in [195, 100].into_iter().zip(day) {
        for (i, square) in row.iter().enumerate() {
            let at = (y * 480 + 74 + i * 83 + 16) * 4;
            let dark = i32::from(picture.rgba[at]);
            assert!(dark + 60 < square[1][0], "the sun is on it: {dark} {square:?}");
        }
    }
}
