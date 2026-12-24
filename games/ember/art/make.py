"""Makes the models and textures of the game from nothing. Run: python3 art/make.py"""
import json, math, random, struct, zlib, os
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets")

# ---- models -------------------------------------------------------------------------------------------------
class Part:
    def __init__(self): self.v, self.n, self.i = [], [], []
    def quad(self, a, b, c, d):
        u = [b[k]-a[k] for k in range(3)]; w = [c[k]-a[k] for k in range(3)]
        n = [u[1]*w[2]-u[2]*w[1], u[2]*w[0]-u[0]*w[2], u[0]*w[1]-u[1]*w[0]]
        l = math.sqrt(sum(x*x for x in n)) or 1; n = [x/l for x in n]
        s = len(self.v); self.v += [a, b, c, d]; self.n += [n]*4; self.i += [s, s+1, s+2, s, s+2, s+3]
    def box(self, c, s, taper=1.0):
        """`taper` narrows the -Z end."""
        x, y, z = [q/2 for q in s]
        p = lambda sx, sy, sz: [c[0]+sx*x*(taper if sz < 0 else 1), c[1]+sy*y*(taper if sz < 0 else 1), c[2]+sz*z]
        P = {(a, b, d): p(a, b, d) for a in (-1, 1) for b in (-1, 1) for d in (-1, 1)}
        for f in ([(-1,-1,1),(1,-1,1),(1,1,1),(-1,1,1)], [(1,-1,-1),(-1,-1,-1),(-1,1,-1),(1,1,-1)],
                  [(1,-1,1),(1,-1,-1),(1,1,-1),(1,1,1)], [(-1,-1,-1),(-1,-1,1),(-1,1,1),(-1,1,-1)],
                  [(-1,1,1),(1,1,1),(1,1,-1),(-1,1,-1)], [(-1,-1,-1),(1,-1,-1),(1,-1,1),(-1,-1,1)]):
            self.quad(*[P[k] for k in f])
    def lathe(self, profile, sides=20, axis="y", at=(0, 0, 0)):
        """Turns [(radius, height)] around an axis: Y up, or -Z ahead."""
        s = len(self.v)
        for k, (r, h) in enumerate(profile):
            a = profile[max(k-1, 0)]; b = profile[min(k+1, len(profile)-1)]
            dr, dh = b[0]-a[0], b[1]-a[1]; l = math.hypot(dr, dh) or 1
            for j in range(sides+1):
                t = 2*math.pi*j/sides; c, z = math.cos(t), math.sin(t)
                v = [r*c, h, r*z]; n = [dh/l*c, -dr/l, dh/l*z]
                if axis == "z": v, n = [v[0], v[2], -v[1]], [n[0], n[2], -n[1]]
                self.v.append([v[q]+at[q] for q in range(3)]); self.n.append(n)
        w = sides+1
        for k in range(len(profile)-1):
            for j in range(sides):
                a, b, c, d = s+k*w+j, s+k*w+j+1, s+(k+1)*w+j+1, s+(k+1)*w+j
                self.i += [a, c, b, a, d, c]

def glb(name, parts, materials):
    blob, views, acc, prims = b"", [], [], []
    def put(data, target):
        nonlocal blob
        views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(data), "target": target})
        blob += data + b"\0" * (-len(data) % 4); return len(views)-1
    for m, p in parts:
        flat = lambda l: struct.pack("<%df" % (3*len(l)), *[x for v in l for x in v])
        acc.append({"bufferView": put(flat(p.v), 34962), "componentType": 5126, "count": len(p.v), "type": "VEC3",
                    "min": [min(v[k] for v in p.v) for k in range(3)], "max": [max(v[k] for v in p.v) for k in range(3)]})
        acc.append({"bufferView": put(flat(p.n), 34962), "componentType": 5126, "count": len(p.n), "type": "VEC3"})
        acc.append({"bufferView": put(struct.pack("<%dI" % len(p.i), *p.i), 34963), "componentType": 5125, "count": len(p.i), "type": "SCALAR"})
        n = len(acc); prims.append({"attributes": {"POSITION": n-3, "NORMAL": n-2}, "indices": n-1, "material": m})
    doc = {"asset": {"version": "2.0", "generator": "art/make.py"}, "scene": 0, "scenes": [{"nodes": [0]}],
           "nodes": [{"mesh": 0, "name": name}], "meshes": [{"name": name, "primitives": prims}],
           "materials": materials, "accessors": acc, "bufferViews": views, "buffers": [{"byteLength": len(blob)}],
           "extensionsUsed": ["KHR_materials_emissive_strength"]}
    text = json.dumps(doc).encode(); text += b" " * (-len(text) % 4)
    with open(os.path.join(OUT, "models", name + ".glb"), "wb") as f:
        f.write(struct.pack("<III", 0x46546C67, 2, 28+len(text)+len(blob)))
        f.write(struct.pack("<II", len(text), 0x4E4F534A) + text + struct.pack("<II", len(blob), 0x004E4942) + blob)

def mat(name, color, metal, rough, glow=None, strength=1):
    m = {"name": name, "pbrMetallicRoughness": {"baseColorFactor": color+[1], "metallicFactor": metal, "roughnessFactor": rough}}
    if glow: m["emissiveFactor"] = glow; m["extensions"] = {"KHR_materials_emissive_strength": {"emissiveStrength": strength}}
    return m

# The caster: a lantern with a barrel and a stock. The grip is at the origin and it shoots to -Z.
iron, brass, wood, coal = Part(), Part(), Part(), Part()
iron.lathe([(0, .02), (.034, .02), (.034, .42), (.05, .44), (.056, .50), (.044, .52), (.03, .50), (.03, .40)], 16, "z", (0, .06, 0))
iron.box([0, .06, .02], [.075, .1, .2]); iron.box([0, .125, -.02], [.02, .03, .1])
iron.box([0, -.01, -.02], [.012, .05, .08])
brass.lathe([(.036, .13), (.046, .13), (.046, .16), (.036, .16)], 16, "z", (0, .06, 0))
brass.lathe([(.036, .34), (.046, .34), (.046, .37), (.036, .37)], 16, "z", (0, .06, 0))
for a in range(6):                                           # The cage around the coal, above the breech.
    t = a*math.pi/3; brass.box([.055*math.cos(t), .175, -.02+.055*math.sin(t)], [.01, .13, .01])
brass.lathe([(0, .235), (.068, .235), (.062, .25), (.02, .275), (0, .28)], 16, "y", (0, 0, -.02))
brass.lathe([(0, .105), (.068, .105), (.068, .118), (0, .118)], 16, "y", (0, 0, -.02))
coal.lathe([(0, .12), (.03, .13), (.043, .165), (.036, .2), (.015, .228), (0, .232)], 12, "y", (0, 0, -.02))
wood.box([0, -.045, .035], [.04, .13, .055]); wood.box([0, .035, .2], [.045, .085, .2], .8)
wood.box([0, .015, .3], [.05, .13, .03]); wood.box([0, .018, -.26], [.05, .035, .16], .9)
glb("caster", [(0, iron), (1, brass), (2, wood), (3, coal)],
    [mat("iron", [.16, .165, .18], .9, .42), mat("brass", [.72, .48, .2], 1, .3), mat("wood", [.2, .1, .055], 0, .7),
     mat("coal", [.9, .35, .1], 0, .6, [1, .42, .1], 2.4)])

# An urn, with its middle at the origin so that it tumbles well.
clay, band = Part(), Part()
clay.lathe([(0, -.4), (.16, -.4), (.17, -.37), (.14, -.33), (.24, -.18), (.3, .0), (.28, .15), (.17, .27), (.13, .32),
            (.19, .39), (.2, .41), (.17, .41), (.1, .33), (0, .3)], 22)
band.lathe([(.3, -.03), (.312, -.03), (.312, .05), (.3, .05)], 22)
glb("urn", [(0, clay), (1, band)], [mat("clay", [.36, .2, .13], 0, .78), mat("band", [.1, .15, .17], .2, .5)])

# ---- textures -----------------------------------------------------------------------------------------------
def png(name, w, h, rows):
    chunk = lambda k, d: struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d))
    raw = b"".join(b"\0" + bytes(r) for r in rows)
    with open(os.path.join(OUT, "textures", name), "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))

def noise(n, cells, rng):
    """Smooth noise that repeats."""
    g = [[rng.random() for _ in range(cells)] for _ in range(cells)]
    s = lambda t: t*t*(3-2*t)
    out = []
    for y in range(n):
        fy = y*cells/n; y0 = int(fy); ty = s(fy-y0); A, B = g[y0], g[(y0+1) % cells]; row = []
        for x in range(n):
            fx = x*cells/n; x0 = int(fx); tx = s(fx-x0); x1 = (x0+1) % cells
            row.append((A[x0]*(1-tx)+A[x1]*tx)*(1-ty)+(B[x0]*(1-tx)+B[x1]*tx)*ty)
        out.append(row)
    return out

def stones(name, n, rows, columns, gap, tint, seed):
    """Laid stones, as a picture and as bumps. Every row has its own joints."""
    rng = random.Random(seed)
    layers = [(noise(n, c, rng), w) for c, w in ((4, .5), (16, .3), (64, .2), (128, .15))]
    height, color = [[0]*n for _ in range(n)], [[0]*n for _ in range(n)]
    rh = n/rows
    joints = []
    for r in range(rows):
        k = columns + rng.randint(-1, 1); off = rng.random()*n/k
        cuts = [off + (i + rng.uniform(-.16, .16))*n/k for i in range(k)]
        joints.append((cuts, [rng.uniform(.72, 1.08) for _ in range(k)], [rng.uniform(-.1, .1) for _ in range(k)]))
    for y in range(n):
        r = int(y/rh); cuts, shades, lifts = joints[r]; dy = min(y-r*rh, (r+1)*rh-y)
        for x in range(n):
            rough = sum(l[y][x]*w for l, w in layers)
            i = max((i for i in range(len(cuts)) if cuts[i] <= x), default=len(cuts)-1)
            nxt = cuts[(i+1) % len(cuts)]; a = (x-cuts[i]) % n; b = (nxt-x) % n
            d = min(dy, a, b) + (layers[2][0][y][x]-.5)*5
            e = max(0, min(1, (d-gap)/(gap*1.6)))
            height[y][x] = e*(1+lifts[i]) + rough*.35
            color[y][x] = (.42+.58*e)*shades[i]*(.62+rough*.55)
    bump, pic = [], []
    for y in range(n):
        a, b = [], []
        for x in range(n):
            dx = (height[y][(x+1) % n]-height[y][x-1])*2.2; dy = (height[(y+1) % n][x]-height[y-1][x])*2.2
            l = math.sqrt(dx*dx+dy*dy+1)
            a += [int(127.5+127.5*-dx/l), int(127.5+127.5*dy/l), int(127.5+127.5/l)]
            b += [max(0, min(255, int(255*c*color[y][x]))) for c in tint]
        bump.append(a); pic.append(b)
    png(name + ".png", n, n, pic); png(name + "_bumps.png", n, n, bump)

stones("flags", 512, 4, 4, 4, (.9, .88, .84), 7)
stones("bricks", 512, 8, 4, 3, (.92, .87, .8), 11)

# ---- music --------------------------------------------------------------------------------------------------
def night(name, seconds=24, rate=22050):
    """A low drone, a slow bell and wind. Its end fits its beginning."""
    import array
    rng = random.Random(5); n = seconds*rate; out = [0.0]*n; tau = 2*math.pi
    whole = lambda f: round(f*seconds)/seconds                       # Only whole waves fit into the loop.
    for f, a, slow in ((55, .2, 1), (55.4, .14, 2), (82.5, .11, 3), (110.3, .05, 2), (164.8, .025, 5)):
        f = whole(f); s = slow/seconds
        for i in range(n):
            t = i/rate; out[i] += a*(.65+.35*math.sin(tau*s*t+f))*math.sin(tau*f*t+.6*math.sin(tau*whole(f/2)*t))
    low = 0.0
    for lap in range(2):                                             # Twice, so that the filter has settled.
        r = random.Random(9)
        for i in range(n):
            low += (r.uniform(-1, 1)-low)*(.035+.02*math.sin(tau*3*i/n)); wind = low*(.5+.5*math.sin(tau*2*i/n))
            if lap: out[i] += wind*.5
    for at, f in ((1, 220), (5.5, 261.6), (9, 164.8), (13, 220), (16, 196), (20.5, 146.8)):
        for i in range(int(4.5*rate)):
            t = i/rate; e = math.exp(-t*1.1)*min(1, t*60)
            out[(int(at*rate)+i) % n] += .11*e*(math.sin(tau*f*t)+.5*math.exp(-t*2)*math.sin(tau*f*2.76*t))
    for beat in range(seconds):                                      # A far drum.
        if beat % 4 in (0, 3):
            for i in range(int(.5*rate)):
                t = i/rate; out[(beat*rate+i) % n] += .3*math.exp(-t*9)*math.sin(tau*(48+30*math.exp(-t*18))*t)
    top = max(abs(x) for x in out)
    data = array.array("h", (int(x/top*21000) for x in out)).tobytes()
    with open(os.path.join(OUT, "music", name), "wb") as f:
        f.write(b"RIFF"+struct.pack("<I", 36+len(data))+b"WAVEfmt "+struct.pack("<IHHIIHH", 16, 1, 1, rate, rate*2, 2, 16)
                + b"data"+struct.pack("<I", len(data))+data)

night("night.wav")
