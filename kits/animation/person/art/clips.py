# The clips by name. `person.py` runs this file.
def old(name, *cut):
    clip = kay.clip(name)
    return clip.straight(*cut) if cut else clip


def lib(name, source=None, keep=0.4, **more):
    return level(bring(source or (one if name in one.rig.clips else two), name, kay, **more), keep)


def shield_up(clip, part=0.5):
    """The left hand holds a shield in front of the body instead of in the ground."""
    return clip.mixed(Clip(kay, *old("Melee_Blocking").at(np.zeros(len(clip.turns))), clip.length), part, LEFT_ARM)


def quick(name, first, blow, new, last, end, after=0.12):
    """A blow that comes sooner: what is before it goes by faster. `blow`: from and to in the old clip, `new`: when it
    begins."""
    a, b = blow
    return old(name).when([(0, first), (new, a), (new + (b - a), b), (new + (b - a) + after, b + after), (end, last)])


def calm(name, most=45):
    """A blade that turns further than this many degrees in a 60th of a second is no longer seen as one movement. The
    clip takes its time there, and becomes that much longer."""
    clip = clips[name]
    out = clip.world()
    way = turn(out.heading("handslot.r"), UP)
    far = np.degrees(np.arccos(np.clip(np.sum(way[1:] * way[:-1], 1), -1, 1))) * RATE / 60
    slow = soft(np.maximum(far / most, 1), 1)
    new = np.concatenate([[0], np.cumsum(slow)]) / RATE
    times = np.linspace(0, new[-1], round(new[-1] * RATE) + 1)
    clips[name] = Clip(clip.rig, *clip.at(np.interp(times, new, clip.times)), new[-1])
    if new[-1] > clip.length + 0.01:            # For the windows in graphs.py.
        print(f"{name}: {clip.length:.2f} s is {new[-1]:.2f} now;",
              " ".join(f"{t:.2f}>{np.interp(t, clip.times, new):.2f}" for t in np.arange(0, clip.length, 0.04)))


def upright(clip, hand, lean):
    """The right hand holds a staff that stands, and leans some degrees to the front."""
    out = clip.world()
    out.limb(("upperarm.r", "lowerarm.r", "wrist.r"), hand, (-0.7, -0.8, -0.4))
    up = np.array([0, np.cos(np.radians(lean)), np.sin(np.radians(lean))])
    out.swing("wrist.r", between(turn(out.heading("handslot.r"), UP), np.broadcast_to(up, (len(out.w), 3))))
    return out.clip()


def held(name):
    """What the arms of a clip do on average, for a layer that holds something."""
    clip = old(name)
    turns = unit(np.sum(clip.turns * np.sign(np.sum(clip.turns * clip.turns[:1], -1, keepdims=True)), 0))
    return Clip(kay, np.stack([turns, turns]), np.stack([clip.places.mean(0)] * 2), 0.1)


# --- On foot. `tidy` measures the speed of a clip with one of the words walk, run and sprint in its name.
clips["idle"], clips["idle_2"] = IDLE, old("Idle_B")
walk, run = old("Walking_B"), old("Running_A")
clips["walk"], clips["walk_back"] = walk, old("Walking_Backwards")
clips["walk_left"], clips["walk_right"] = aside(walk, 70), aside(walk, 70, sign=-1)
clips["run"], clips["sprint"] = run, planted(old("Running_B"), (0.2, 0.6), 0.066, 0.3, 0.28, 4.4 / SIZE)
clips["run_back"] = into(run.reversed(), spine=always(-12, 0, 0), chest=always(-4, 0, 0), head=always(10, 0, 0))
clips["run_left"], clips["run_right"] = aside(run, 78, 14), aside(run, 78, 14, -1)

UPRIGHT = dict(spine=always(-16, 0, 0), chest=always(-8, 0, 0), head=always(12, 0, 0))
clips["crouch"] = into(lib("Crouch_Idle_Loop", keep=0.2), **UPRIGHT)
crouch = into(lib("Crouch_Fwd_Loop", keep=0.2, step=0.55), **UPRIGHT).straight(0, 2, 1.0)
clips["crouch_walk"], clips["crouch_walk_back"] = crouch, crouch.reversed()
clips["crouch_walk_left"], clips["crouch_walk_right"] = aside(crouch, 60, 10), aside(crouch, 60, 10, -1)
clips["crawl"] = old("Crawling")


def air(hips, lean, look, hands, feet, toes, seconds=0.8):
    """A pose in the air with a little life in it. Left first: where the hands and the feet are, and how far the toes
    point down."""
    k = Keys(seconds)
    sway = np.sin(np.linspace(0, 2 * np.pi, len(k.t)))[:, None]
    k.body([(0, hips)], spine=always(lean, 0, 0), chest=always(lean / 2, 0, 0), head=always(look, 0, 0))
    rest, _ = kay.world(kay.turns[None], kay.places[None])
    for s, sign, hand, foot, down in zip("lr", (1, -1), hands, feet, toes):
        k.out.limb((f"upperarm.{s}", f"lowerarm.{s}", f"wrist.{s}"), np.array(hand)
                   + sway * np.array([0, 0.03, 0.02 * sign]), (sign * 0.6, -0.6, -0.6))
        k.out.limb((f"upperleg.{s}", f"lowerleg.{s}", f"foot.{s}"), np.array(foot)
                   + sway * np.array([0, 0.01 * sign, 0.02 * sign]), (sign * 0.25, 0.1, 1.0))
        for i in k.out.below(f"foot.{s}"):
            k.out.w[:, i] = mul(euler(down, sign * 8, 0), rest[0, i])
    return k.out.settle().clip()


clips["jump"], clips["land"] = old("Jump_Start").straight(0.26, 0.6, 0.2), old("Jump_Land")
clips["leap"] = air((0, 0.04, 0), 4, -6, [(0.6, 1.0, 0.14), (-0.6, 1.0, 0.14)],
                    [(0.15, 0.17, -0.12), (-0.15, 0.34, 0.12)], (45, 15))
clips["hover"] = air((0, 0.02, 0), 8, -2, [(0.67, 1.16, 0.06), (-0.67, 1.16, 0.06)],
                     [(0.17, 0.27, -0.04), (-0.17, 0.35, 0.13)], (30, 10))
clips["fall"] = air((0, 0, 0), 2, 12, [(0.6, 1.4, 0.0), (-0.6, 1.4, 0.0)], [(0.17, 0.17, 0.05), (-0.17, 0.2, -0.1)],
                    (15, 30))
clips["bound_up"] = air((0, 0.03, 0), 10, -8, [(0.42, 0.92, -0.3), (-0.34, 1.06, 0.42)],
                        [(0.13, 0.4, 0.3), (-0.13, 0.17, -0.3)], (-5, 60))
clips["bound"] = air((0, 0.03, 0), 10, -4, [(0.5, 1.0, -0.22), (-0.4, 1.08, 0.36)],
                     [(0.13, 0.34, 0.36), (-0.13, 0.28, -0.36)], (-12, 75))
clips["bound_down"] = air((0, 0, 0), 6, 4, [(0.62, 1.22, -0.12), (-0.56, 1.24, 0.26)],
                          [(0.13, 0.19, 0.27), (-0.13, 0.3, -0.27)], (-10, 60))
for side in ("Forward", "Backward", "Left", "Right"):
    clips["dodge" + {"Forward": "", "Backward": "_back"}.get(side, "_" + side.lower())] = old(f"Dodge_{side}")
clips["roll"] = touching(lib("Roll", keep=0.7).when([(0, 0.05), (0.1, 0.22), (0.42, 0.7), (0.55, 0.9), (0.85, 1.35)]),
                         0.06, 0.56)
clips["slide"], clips["slide_on"], clips["slide_up"] = (lib(f"Slide_{part}", keep=0.6)
                                                        for part in ("Start", "Loop", "Exit"))
clips["push"] = lib("Push_Loop", keep=0.3, step=0.55).straight(0, 2 + 2 / 3, 1.6)
clips["push_idle"] = clips["push"].straight(0, 0.05)

# --- In water. The surface is 0.9 metres above the root, whether somebody swims or waits.
clips["swim"] = at_height(lib("Swim_Fwd_Loop", keep=0.3), 0.74 / SIZE)
clips["swim_idle"] = at_height(lib("Swim_Idle_Loop"), 0.84 / SIZE)

# --- With one hand. The first two and the third come from one movement, so that each begins where the last ends.
clips["strike"] = facing(after(lib("Sword_Regular_A", keep=0.7),
                               lib("Sword_Regular_A_Rec", keep=0.7).straight(0.08, 0.75)))
clips["strike_2"] = facing(shield_up(after(lib("Sword_Regular_B", keep=0.6),
                                           lib("Sword_Regular_B_Rec", keep=0.6).straight(0.08, 0.85)), 0.9))
clips["strike_3"] = shield_up(lib("Sword_Regular_C", keep=0.7).when([(0, 0), (0.16, 0.28), (0.36, 0.64), (0.43, 0.76),
                                                                     (0.6, 1.0), (1.1, 1.9)]))
clips["heavy"] = old("Melee_1H_Attack_Jump_Chop").when([(0, 0.05), (0.12, 0.24), (0.42, 0.66), (0.50, 0.78),
                                                        (0.75, 1.0), (1.05, 1.33)])
clips["thrust"] = into(old("Melee_1H_Attack_Stab").when([(0, 0.06), (0.09, 0.2), (0.2, 0.34), (0.3, 0.46), (0.9, 1.3)]),
                       [(0, (0, 0, 0)), (0.09, (0, -0.03, -0.08)), (0.22, (0, -0.07, 0.17)), (0.42, (0, -0.06, 0.15)),
                        (0.8, (0, 0, 0))],
                       [(0, (0, 0, 0)), (0.09, (-5, -14, 0)), (0.22, (14, 16, 0)), (0.42, (12, 14, 0)),
                        (0.8, (0, 0, 0))])
clips["spin"] = shield_up(lib("Sword_Heavy_Combo", keep=0.5).when([(0, 1.02), (0.1, 1.2), (0.46, 1.95), (0.6, 2.12),
                                                                   (1.0, 2.2)]))
clips["spin"] = clips["spin"].mixed(Clip(kay, *IDLE.at(np.zeros(61)), 1.0), smooth((clips["spin"].times - 0.6) / 0.34))
for name in ("strike_2", "strike_3", "spin"):
    calm(name)

# --- With two short weapons
clips["dual_strike"] = quick("Melee_Dualwield_Attack_Slice", 0.2, (0.62, 0.8), 0.24, 1.3, 0.8)
clips["dual_strike_2"] = quick("Melee_Dualwield_Attack_Chop", 0.05, (0.38, 0.9), 0.22, 1.5, 1.1)
clips["dual_thrust"] = quick("Melee_Dualwield_Attack_Stab", 0.05, (0.3, 0.45), 0.18, 1.3, 0.8)

# --- The shield
clips["block"] = old("Melee_Blocking")
clips["blocked"] = old("Melee_Block_Hit")
clips["bash"] = quick("Melee_Block_Attack", 0.05, (0.36, 0.48), 0.2, 1.0, 0.75)
clips["parry"], clips["block_broken"] = lib("Shield_OneShot"), lib("Idle_Shield_Break", keep=0.7)

# --- With both hands
clips["two_idle"] = old("Melee_2H_Idle")
slash = old("Melee_2H_Attack_Slice").when([(0, 0.06), (0.1, 0.2), (0.2, 0.33), (0.3, 0.46), (0.45, 0.6), (0.8, 1.08)])
clips["two_strike"] = slash
clips["two_strike_2"] = old("Melee_2H_Attack_Slice").when([(0, 0.8), (0.1, 0.52), (0.2, 0.42), (0.3, 0.3), (0.45, 0.22),
                                                           (0.8, 0.02)])
clips["two_chop"] = quick("Melee_2H_Attack_Chop", 0.15, (0.66, 0.88), 0.34, 1.6, 1.15)
clips["two_thrust"] = quick("Melee_2H_Attack_Stab", 0.05, (0.3, 0.45), 0.2, 1.5, 0.95)
clips["two_spin"] = old("Melee_2H_Attack_Spin").when([(0, 0.05), (0.4, 0.56), (0.9, 1.3), (1.6, 2.35)])
clips["two_whirl"] = old("Melee_2H_Attack_Spinning")

def arms_up(clip, degrees):
    """Both arms turn together about the line of the shoulders, so what they hold stays in both hands."""
    out = clip.world()
    side = unit(out.bone("upperarm.l") - out.bone("upperarm.r"))
    for s in "lr":
        out.swing(f"upperarm.{s}", about(side, -curve(degrees, out.times)))
    return out.clip()


clips["two_block"] = into(arms_up(clips["two_idle"], [(0, 42)]), spine=always(-6, 0, 0), head=always(8, 0, 0))
clips["two_blocked"] = into(arms_up(clips["two_idle"].straight(0, 0.5), [(0, 42), (0.08, 62), (0.25, 48), (0.5, 42)]),
                            spine=[(0, (-6, 0, 0)), (0.08, (-16, 0, 0)), (0.25, (-9, 0, 0)), (0.5, (-6, 0, 0))],
                            head=always(8, 0, 0))

# --- With bare hands
clips["fists"] = old("Melee_Unarmed_Idle")
clips["punch"] = quick("Melee_Unarmed_Attack_Punch_A", 0.1, (0.34, 0.48), 0.16, 1.1, 0.7)
clips["kick"] = quick("Melee_Unarmed_Attack_Kick", 0.08, (0.28, 0.45), 0.18, 0.93, 0.72)
clips["punch_2"] = after(lib("Melee_Hook", keep=0.6), lib("Melee_Hook_Rec", keep=0.6).straight(0.05, 0.5))

# --- Things that shoot, and spells
clips["bow_idle"] = old("Ranged_Bow_Idle")
clips["bow_draw"] = old("Ranged_Bow_Draw", 0, 1)
clips["bow_aim"] = old("Ranged_Bow_Aiming_Idle")
clips["bow_shoot"] = old("Ranged_Bow_Release", 0, 0.7)
clips["pistol_aim"] = old("Ranged_1H_Aiming", 0.4, 1.067)
clips["pistol_shoot"] = old("Ranged_1H_Shooting")
clips["pistol_reload"] = old("Ranged_1H_Reload")
clips["rifle_aim"] = old("Ranged_2H_Aiming", 0.4, 1.6)
clips["rifle_shoot"] = old("Ranged_2H_Shooting")
clips["rifle_reload"] = old("Ranged_2H_Reload")
clips["rifle_hold"], clips["bow_hold"] = held("Running_HoldingRifle"), held("Running_HoldingBow")
clips["staff_hold"] = upright(held("Ranged_Magic_Spellcasting"), (-0.5, 0.86, 0.26), 7)
clips["cast"] = old("Ranged_Magic_Shoot")
clips["cast_long"] = quick("Ranged_Magic_Spellcasting_Long", 0.2, (1.35, 1.55), 0.8, 2.5, 1.7)
clips["casting"] = old("Ranged_Magic_Spellcasting")
clips["cast_raise"] = old("Ranged_Magic_Raise")
clips["summon"] = quick("Ranged_Magic_Summon", 0.1, (2.7, 3.1), 1.3, 4.3, 2.5)

# --- Climbing. One round of the clip goes 0.6 metres up: two rungs. The wall is 0.35 metres in front of the root.
def on_wall(k, s, sign, hand, foot):
    k.out.limb((f"upperarm.{s}", f"lowerarm.{s}", f"wrist.{s}"), hand, (sign * 1.0, -0.6, 0.1))
    k.out.limb((f"upperleg.{s}", f"lowerleg.{s}", f"foot.{s}"), foot, (sign * 0.8, 0.2, 1.0))
    rest, _ = kay.world(kay.turns[None], kay.places[None])
    for i in k.out.below(f"wrist.{s}"):
        # Palms to the wall, fingers up.
        k.out.w[:, i] = mul(euler(-80, 0, 0), mul(about(UP, -90.0 * sign), rest[0, i]))
    for i in k.out.below(f"foot.{s}"):
        k.out.w[:, i] = mul(euler(-12, sign * 14, 0), rest[0, i])


def climb(seconds=0.8, rung=0.3 / SIZE):
    k = Keys(seconds)
    half = seconds / 2
    k.body([(0, (0.05, 0.1, 0.02)), (half / 2, (0, 0.13, 0.02)), (half, (-0.05, 0.1, 0.02)),
            (half * 1.5, (0, 0.13, 0.02)), (seconds, (0.05, 0.1, 0.02))],
           [(0, (4, 0, -5)), (half, (4, 0, 5)), (seconds, (4, 0, -5))],
           [(0, (0, -8, 0)), (half, (0, 8, 0)), (seconds, (0, -8, 0))],
           [(0, (0, -8, 4)), (half, (0, 8, -4)), (seconds, (0, -8, 4))],
           [(0, (-16, 12, 4)), (half, (-16, -12, -4)), (seconds, (-16, 12, 4))])

    def path(first, x, high, z, off):
        """Down with the wall for one half, and up through the air in the other. `first`: it holds the wall at the
        start."""
        t = k.t if first else k.t + half
        t = np.where(t >= seconds - 1e-9, t - seconds, t)
        out = curve([(0, (x, high - rung, z)), (half * 0.35, (x, high - rung * 0.75, z - off)),
                     (half * 0.75, (x, high + 0.03, z - off * 0.8)), (half, (x, high, z))], t - half)
        down = t < half
        out[down] = np.stack([np.full(down.sum(), x), high - rung * t[down] / half, np.full(down.sum(), z)], 1)
        return out
    for s, sign in (("l", 1), ("r", -1)):
        on_wall(k, s, sign, path(s == "l", sign * 0.37, 1.54, 0.28, 0.08),
                path(s == "r", sign * 0.19, 0.52, 0.20, 0.08))
    return k.out.settle().clip()


LEDGE = 1.5                                     # Where the hands hold it. The edge is 1.15 metres above the root.


def hang(seconds=2.4):
    k = Keys(seconds)
    q = seconds / 4
    k.body([(0, (0, 0.08, -0.04)), (q, (0.02, 0.09, -0.02)), (2 * q, (0, 0.08, -0.04)), (3 * q, (-0.02, 0.09, -0.02)),
            (seconds, (0, 0.08, -0.04))],
           [(0, (-4, 0, 0)), (q, (-4, 0, 4)), (2 * q, (-4, 0, 0)), (3 * q, (-4, 0, -4)), (seconds, (-4, 0, 0))],
           head=[(0, (-14, 0, 0)), (2 * q, (-10, 8, 0)), (seconds, (-14, 0, 0))])
    for s, sign in (("l", 1), ("r", -1)):
        on_wall(k, s, sign, curve([(0, (sign * 0.36, LEDGE, 0.28))], k.t),
                curve([(0, (sign * 0.15, 0.17, -0.02)), (q, (sign * 0.15 + 0.05, 0.19, 0.03 * sign)),
                       (2 * q, (sign * 0.15, 0.17, -0.02)), (3 * q, (sign * 0.15 - 0.05, 0.19, -0.03 * sign)),
                       (seconds, (sign * 0.15, 0.17, -0.02))], k.t))
    return k.out.settle().clip()


def pull_up(seconds=1.0):
    """The game moves the root: up by the height of the edge from 0.05 to 0.55 seconds, 0.45 metres ahead from 0.4 to
    0.8."""
    k = Keys(seconds)
    up = smooth((k.t - 0.05) / 0.5) * 1.15 / SIZE
    ahead = smooth((k.t - 0.4) / 0.4) * 0.45 / SIZE
    k.body([(0, (0, 0.08, -0.04)), (0.15, (0, 0.0, -0.06)), (0.35, (0, 0.06, -0.1)), (0.55, (0, -0.12, -0.1)),
            (0.7, (0, -0.14, 0)), (seconds, (0, 0, 0))],
           [(0, (-4, 0, 0)), (0.3, (14, 0, 0)), (0.5, (40, 0, 0)), (0.7, (24, 0, 0)), (seconds, (0, 0, 0))],
           [(0, (0, 0, 0)), (0.5, (16, 0, 0)), (0.7, (10, 0, 0)), (seconds, (0, 0, 0))],
           head=[(0, (-14, 0, 0)), (0.3, (-26, 0, 0)), (0.5, (-34, 0, 0)), (0.75, (-20, 0, 0)), (seconds, (0, 0, 0))])
    rest, _ = kay.world(kay.turns[None], kay.places[None])
    holds = 1 - smooth((k.t - 0.55) / 0.2)
    steps = {"l": [(0, (0.15, 0.17, -0.02)), (0.2, (0.15, 0.12, -0.12)), (0.42, (0.2, 0.42, -0.02)),
                   (0.55, (0.18, 0.145, 0.08)), (seconds, (0.18, 0.145, 0.04))],
             "r": [(0, (-0.15, 0.17, -0.02)), (0.25, (-0.15, 0.1, -0.16)), (0.5, (-0.17, 0.12, -0.3)),
                   (0.62, (-0.2, 0.3, -0.16)), (0.76, (-0.18, 0.145, -0.04)), (seconds, (-0.18, 0.145, -0.04))]}
    for s, sign in (("l", 1), ("r", -1)):
        hand = np.stack([np.full(len(k.t), sign * 0.36), LEDGE - up, 0.28 - ahead], 1)
        k.out.limb((f"upperarm.{s}", f"lowerarm.{s}", f"wrist.{s}"), hand, (sign * 1.0, 0.1, -0.6), holds)
        k.out.limb((f"upperleg.{s}", f"lowerleg.{s}", f"foot.{s}"), curve(steps[s], k.t), (sign * 0.5, 0.2, 1.0))
        flat = smooth((k.t - 0.1) / 0.3)
        for i in k.out.below(f"wrist.{s}"):
            wall = mul(euler(-80 * (1 - flat), 0, 0), mul(about(UP, np.full(len(k.t), -90.0 * sign)), rest[0, i]))
            k.out.w[:, i] = mix(k.out.w[:, i], wall, holds)
        toes = curve([(0, -12), (0.25, 25), (0.5, 20 if s == "l" else 45), (0.58, 0 if s == "l" else 40), (0.76, 0),
                      (seconds, 0)], k.t)
        for i in k.out.below(f"foot.{s}"):
            k.out.w[:, i] = mul(euler(toes, sign * 10, 0), rest[0, i])
    return k.out.settle().clip()


clips["climb"], clips["hang"], clips["pull_up"] = climb(), hang(), pull_up()
clips["climb_down"], clips["climb_hold"] = clips["climb"].reversed(), clips["climb"].straight(0, 0.02)

# --- Hurt
clips["hurt"], clips["hurt_hard"] = old("Hit_A"), old("Hit_B")
clips["knocked"] = pillow(lib("Hit_Knockback", keep=0.7))
clips["die"] = old("Death_B").when([(0, 0.05), (0.2, 0.4), (0.55, 1.3), (0.9, 1.68), (1.3, 2.4)])
clips["die_back"] = old("Death_A")
clips["rise"] = old("Death_B").when([(0, 2.4), (0.4, 1.68), (0.75, 1.3), (1.2, 0.3), (1.4, 0.05)])
clips["rise_back"] = pillow(lib("LayToIdle", keep=0.7)).straight(0, 1.53, 1.2)

# --- With others
def nod():
    return Keys(1.3).body(head=[(0, (0, 0, 0)), (0.2, (20, 0, 0)), (0.42, (-4, 0, 0)), (0.64, (16, 0, 0)),
                                (0.86, (-2, 0, 0)), (1.3, (0, 0, 0))]).clip()


def shake():
    return Keys(1.4).body(chest=[(0, (0, 0, 0)), (0.2, (0, 5, 0)), (0.5, (0, -5, 0)), (0.8, (0, 4, 0)),
                                 (1.4, (0, 0, 0))],
                          head=[(0, (0, 0, 0)), (0.2, (4, 26, 0)), (0.5, (4, -26, 0)), (0.8, (4, 20, 0)),
                                (1.08, (3, -12, 0)), (1.4, (0, 0, 0))]).clip()


clips["yes"] = nod()
clips["no"] = shake()
clips["talk"] = lib("Idle_Talking_Loop")
clips["wait"] = lib("Idle_FoldArms_Loop")
clips["wave"], clips["cheer"], clips["dance"] = old("Waving"), old("Cheering"), lib("Dance_Loop")
clips["sit_down"] = old("Sit_Chair_Down")
clips["sit"] = old("Sit_Chair_Idle")
clips["sit_up"] = old("Sit_Chair_StandUp")
clips["sit_floor_down"] = old("Sit_Floor_Down")
clips["sit_floor"] = old("Sit_Floor_Idle")
clips["sit_floor_up"] = old("Sit_Floor_StandUp")
clips["lie_down"] = old("Lie_Down").straight(0, 3, 2.2)
clips["sleep"] = old("Lie_Idle")
clips["wake"] = old("Lie_StandUp").straight(0, 2.33, 1.8)

# --- Work
clips["pick_up"] = old("PickUp")
clips["interact"] = old("Interact")
clips["open"] = lib("Chest_Open")
clips["drink"] = old("Use_Item")
clips["throw"] = quick("Throw", 0.15, (0.6, 0.76), 0.28, 1.37, 0.95)
clips["carry"] = lib("Walk_Carry_Loop")
for name, theirs in (("chop", "Chopping"), ("dig", "Digging"), ("mine", "Pickaxing"), ("hammer", "Hammering"),
                     ("saw", "Sawing"), ("fish", "Fishing_Idle"), ("fish_cast", "Fishing_Cast"),
                     ("fish_reel", "Fishing_Reeling"), ("fish_catch", "Fishing_Catch")):
    clips[name] = old(theirs)
clips["plant"] = lib("Farm_PlantSeed")
clips["water"] = lib("Farm_Watering")
clips["harvest"] = above(into(lib("Farm_Harvest", keep=0.3),
                              chest=[(0, (0, 0, 0)), (0.5, (-30, 0, 0)), (1.3, (-30, 0, 0)), (1.9, (0, 0, 0))],
                              head=[(0, (0, 0, 0)), (0.5, (-14, 0, 0)), (1.3, (-14, 0, 0)), (1.9, (0, 0, 0))]))

for name, theirs in (("skeleton_idle", "Idle"), ("skeleton_walk", "Walking"), ("taunt", "Taunt"),
                     ("skeleton_die", "Death"), ("skeleton_rise", "Death_Resurrect"),
                     ("skeleton_wake", "Awaken_Floor"), ("skeleton_spawn", "Spawn_Ground")):
    clips[name] = old(f"Skeletons_{theirs}")
