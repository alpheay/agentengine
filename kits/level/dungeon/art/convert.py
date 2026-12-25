"""Makes assets/models/dungeon/*.glb and assets/textures/dungeon.webp out of KayKit's Dungeon Pack.

    cargo build --release -p agentengine-animation --example tidy
    python3 -I kits/level/dungeon/art/convert.py <folder with the .gltf files of the pack>

One unit of the pack becomes 0.75 m, so that a cell of 4 units is 3 m wide. Everything is turned round, because the
pack looks to +Z and models here look to -Z.
"""
import json, pathlib, struct, subprocess, sys, tempfile

HERE = pathlib.Path(__file__).resolve()
PIECE, ENGINE = HERE.parents[1], HERE.parents[4]
SCALE = 0.75

# New name: the file of the pack, and what of it. `only` is a node that is taken alone, with its own origin, which is
# where it is hinged. `drop` leaves one out, and `within` takes only what is so near to the middle. `turn` is instead of
# 180, and `move` is in units of the pack before that.
PARTS = {
    "wall": "wall",
    "wall-corner": "wall_corner",
    "wall-t": "wall_Tsplit",
    "wall-cross": "wall_crossing",
    "wall-end": "wall_half_endcap",
    "wall-cracked": "wall_cracked",
    "wall-broken": "wall_broken",
    "wall-pillar": "wall_pillar",
    "wall-arched": "wall_arched",
    "wall-shelves": "wall_shelves",
    "window": "wall_window_open",
    "window-shut": "wall_window_closed",
    "window-barred": "wall_archedwindow_gated",
    "window-arched": "wall_archedwindow_open",
    "wall-barred": "wall_gated",
    "doorway": ("wall_doorway", {"drop": "wall_doorway_door"}),
    "door": ("wall_doorway", {"only": "wall_doorway_door"}),
    "floor": "floor_tile_large",
    "floor-rocks": "floor_tile_large_rocks",
    "floor-small": "floor_tile_small",
    "floor-small-broken": "floor_tile_small_broken_A",
    "floor-small-worn": "floor_tile_small_broken_B",
    "floor-small-weeds": "floor_tile_small_weeds_A",
    "floor-small-moss": "floor_tile_small_weeds_B",
    "floor-small-rune": "floor_tile_small_decorated",
    "floor-grate": "floor_tile_big_grate",
    "dirt": "floor_dirt_large",
    "dirt-rocks": "floor_dirt_large_rocky",
    "dirt-small": "floor_dirt_small_A",
    "dirt-small-b": "floor_dirt_small_B",
    "dirt-small-c": "floor_dirt_small_C",
    "dirt-small-weeds": "floor_dirt_small_weeds",
    "wood": "floor_wood_large",
    "wood-dark": "floor_wood_large_dark",
    "wood-small": "floor_wood_small",
    "wood-small-dark": "floor_wood_small_dark",
    "ceiling": "ceiling_tile",
    "stairs": ("stairs_long", {"turn": 0, "move": [0, 0, -8]}),
    "stairs-steep": ("stairs_narrow", {"turn": 0, "move": [0, 0, -4]}),
    "stairs-wood": ("stairs_wood", {"turn": 0, "move": [0, 0, -6]}),
    "pillar": "pillar",
    "pillar-banner": "pillar_decorated",
    "column": "column",
    "rubble": "rubble_large",
    "rubble-half": "rubble_half",
    "rail": "barrier",
    "spike-trap": ("floor_tile_big_spikes", {"drop": "spikes"}),
    "spikes": ("floor_tile_big_spikes", {"only": "spikes"}),
    "torch": "torch_mounted",
    "torch-stick": "torch",
    "candle": "candle_lit",
    "candles": "candle_triple",
    "banner-red": "banner_red",
    "banner-blue": "banner_blue",
    "banner-green": "banner_green",
    "banner-yellow": "banner_yellow",
    "banner-long-red": "banner_thin_red",
    "banner-long-blue": "banner_thin_blue",
    "banner-shield-red": "banner_shield_red",
    "banner-shield-blue": "banner_shield_blue",
    "banner-wide-red": "banner_triple_red",
    "banner-wide-blue": "banner_triple_blue",
    "barrel": "barrel_large",
    "barrel-full": "barrel_large_decorated",
    "barrel-small": "barrel_small",
    "barrels": "barrel_small_stack",
    "keg": "keg_decorated",
    "crate-large": "box_large",
    "crate-small": "box_small",
    "crates": "crates_stacked",
    "boxes": "box_stacked",
    "trunk": "trunk_large_A",
    "trunk-small": "trunk_medium_B",
    "chest": ("chest", {"drop": "chest_lid"}),
    "chest-lid": ("chest", {"only": "chest_lid"}),
    "chest-gold": ("chest_gold", {"drop": "chest_gold_lid"}),
    "chest-gold-lid": ("chest_gold", {"only": "chest_gold_lid"}),
    "coins": "coin_stack_medium",
    "table": "table_medium",
    "table-set": "table_medium_decorated_A",
    "table-long": "table_long",
    "table-long-set": "table_long_decorated_A",
    "table-feast": "table_long_tablecloth_decorated_A",
    "table-small": "table_small",
    "table-small-set": "table_small_decorated_B",
    "chair": "chair",
    "stool": "stool",
    "shelves": "shelves",
    "shelf": "shelf_large",
    "shelf-candles": "shelf_small_candles",
    "bed": "bed_decorated",
    "bed-straw": "bed_floor",
    "trophy": "sword_shield",
    "keys": "keyring",
    "key": "key",
    "rail-post": ("barrier_column", {"within": 0.36}),
}


def alone(gltf, name):
    """The document with nothing but one node, at its own origin."""
    index = next(i for i, node in enumerate(gltf["nodes"]) if node.get("name") == name)
    node = gltf["nodes"][index]
    at = node.pop("translation", [0, 0, 0])
    gltf["scenes"] = [{"nodes": [index]}]
    gltf["scene"] = 0
    print(f"  {name} belongs at {[round(-at[0] * SCALE, 4), round(at[1] * SCALE, 4), round(-at[2] * SCALE, 4)]}")


def cut(gltf, folder, data, within):
    """Only the triangles that are so near to the middle, from left to right: the column out of a rail."""
    surface = gltf["meshes"][0]["primitives"][0]
    spots, corners = (gltf["accessors"][i] for i in (surface["attributes"]["POSITION"], surface["indices"]))

    def read(accessor, kind):
        view, size = gltf["bufferViews"][accessor["bufferView"]], struct.calcsize(kind)
        start = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
        return [struct.unpack_from(kind, data, start + i * view.get("byteStride", size)) for i in range(accessor["count"])]

    near = [abs(x) <= within for x, _, _ in read(spots, "<fff")]
    flat = iter([corner for corner, in read(corners, "<H")])
    kept = [three for three in zip(flat, flat, flat) if all(near[corner] for corner in three)]
    data += b"\0" * (-len(data) % 4)
    packed = b"".join(struct.pack("<HHH", *three) for three in kept)
    gltf["bufferViews"].append({"buffer": 0, "byteOffset": len(data), "byteLength": len(packed)})
    gltf["accessors"].append({"bufferView": len(gltf["bufferViews"]) - 1, "componentType": 5123, "type": "SCALAR",
                              "count": 3 * len(kept)})
    surface["indices"] = len(gltf["accessors"]) - 1
    gltf["buffers"][0]["byteLength"] = len(data) + len(packed)
    (folder / gltf["buffers"][0]["uri"]).write_bytes(data + packed)


# Places on the picture of the pack.
IRON, DARK, RED = (0.43, 0.12), (0.37, 0.14), (0.42, 0.58)


def gate():
    """Iron bars that fill the arch of `doorway`."""
    upright = [((x - 0.06, 0, -0.07), (x + 0.06, 2.72, 0.07), IRON) for x in (-0.8, -0.4, 0, 0.4, 0.8)]
    return upright + [((-1.05, y - 0.055, -0.06), (1.05, y + 0.055, 0.06), DARK) for y in (0.45, 1.1, 1.75, 2.4)]


def lever():
    """A plate on a wall, in which `lever_handle` moves up and down."""
    return [((-0.2, -0.45, 0), (0.2, 0.45, 0.1), DARK), ((-0.16, -0.16, 0.1), (-0.07, 0.16, 0.26), IRON),
            ((0.07, -0.16, 0.1), (0.16, 0.16, 0.26), IRON)]


def lever_handle():
    """It points up. Its hinge is at its origin."""
    return [((-0.05, 0, -0.05), (0.05, 0.62, 0.05), IRON), ((-0.1, 0.56, -0.1), (0.1, 0.8, 0.1), RED)]


def boxes(folder, name, parts):
    """A model out of boxes, each from corner to corner, in units of the pack and in its colours."""
    points, normals, places, corners = [], [], [], []
    for low, high, color in parts:
        for axis in range(3):
            for end in (0, 1):
                first = len(points)
                a, b = [(1, 2), (2, 0), (0, 1)][axis]
                for u, v in ((0, 0), (1, 0), (1, 1), (0, 1)):
                    point = [0.0, 0.0, 0.0]
                    point[axis], point[a], point[b] = (low, high)[end][axis], (low, high)[u][a], (low, high)[v][b]
                    points.append(point)
                    normals.append([(2.0 * end - 1) * (i == axis) for i in range(3)])
                    places.append(color)
                corners.extend(first + i for i in ((0, 1, 2, 0, 2, 3) if end else (0, 2, 1, 0, 3, 2)))
    lists = [(points, "fff", 5126, "VEC3"), (normals, "fff", 5126, "VEC3"), (places, "ff", 5126, "VEC2")]
    data, views, accessors = b"", [], []
    for rows, kind, number, shape in lists + [([(c,) for c in corners], "H", 5123, "SCALAR")]:
        packed = b"".join(struct.pack("<" + kind, *row) for row in rows)
        views.append({"buffer": 0, "byteOffset": len(data), "byteLength": len(packed)})
        accessors.append({"bufferView": len(views) - 1, "componentType": number, "type": shape, "count": len(rows)})
        data += packed + b"\0" * (-len(packed) % 4)
    sides = list(zip(*points))
    accessors[0] |= {"min": [min(side) for side in sides], "max": [max(side) for side in sides]}
    surface = {"attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2}, "indices": 3, "material": 0}
    (folder / f"{name}.bin").write_bytes(data)
    file = folder / f"{name}.gltf"
    file.write_text(json.dumps({
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"name": name, "mesh": 0}],
        "meshes": [{"primitives": [surface]}], "accessors": accessors, "bufferViews": views,
        "materials": [{"name": "texture", "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicFactor": 0}}],
        "textures": [{"source": 0}], "images": [{"uri": "dungeon_texture.png"}],
        "buffers": [{"uri": f"{name}.bin", "byteLength": len(data)}]}))
    return file


PARTS.update({"gate": gate, "lever": lever, "lever-handle": lever_handle})


def main(raw, wanted):
    tidy = ENGINE / "target/release/examples/tidy"
    models, picture = PIECE / "assets/models/dungeon", PIECE / "assets/textures/dungeon.webp"
    total = 0
    for name, source in PARTS.items():
        if wanted and name not in wanted:
            continue
        source, what = source if isinstance(source, tuple) else (source, {})
        if name.split("-")[0] in ("floor", "dirt", "wood", "spike"):
            what = {"move": [0, -0.05, 0], **what}  # The stones reach above 0 there, and feet would sink into them.
        file = raw / f"{source}.gltf"
        more = []
        with tempfile.TemporaryDirectory() as folder:
            if callable(source):
                (pathlib.Path(folder) / "dungeon_texture.png").symlink_to(raw / "dungeon_texture.png")
                file = boxes(pathlib.Path(folder), name, source())
            if what.keys() & {"only", "move", "within"}:
                gltf = json.loads(file.read_text())
                if "only" in what:
                    alone(gltf, what["only"])
                elif "within" in what:
                    cut(gltf, pathlib.Path(folder), (raw / gltf["buffers"][0]["uri"]).read_bytes(), what["within"])
                else:
                    gltf["nodes"][gltf["scenes"][0]["nodes"][0]]["translation"] = what["move"]
                # What it needs lies beside the old one.
                for part in gltf["buffers"] + gltf["images"]:
                    beside = pathlib.Path(folder) / part["uri"]
                    beside.exists() or beside.symlink_to(raw / part["uri"])
                file = pathlib.Path(folder) / f"{name}.gltf"
                file.write_text(json.dumps(gltf))
            if "drop" in what:
                more = ["--drop", what["drop"]]
            out = models / f"{name}.glb"
            command = [tidy, file, "--out", out, "--share", picture, "--scale", SCALE, "--turn", what.get("turn", 180),
                       "--ground", "false", "--texture", 256, "--picture", "webp", *more]
            done = subprocess.run([str(part) for part in command], capture_output=True, text=True, cwd=ENGINE)
        if done.returncode:
            sys.exit(f"{name}: {done.stderr}")
        faces = next(line for line in done.stdout.splitlines() if line.startswith("surfaces"))
        total += out.stat().st_size
        print(f"{name}: {out.stat().st_size / 1000:.1f} KB, {faces}")
    print(f"{total / 1000:.0f} KB, and the picture has {picture.stat().st_size / 1000:.1f} KB")


main(pathlib.Path(sys.argv[1]).resolve(), sys.argv[2:])
