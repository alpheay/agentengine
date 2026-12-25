"""Writes the graphs of this piece. They share most of their text, and a game wants each in one file.

python3 graphs.py FOLDER"""
import re
import sys

HEAD = """# {about}
# {more}
clips_from = "animations/person.glb"            # The movements of all persons. Each clip can be played by its name.
start = "ground"

[parameters]                                    # The step of the game writes them for whoever has a `character`.
ahead = "told"                                  # Metres per second to the front, and to the right.
side = "told"
speed = 0.0
grounded = true
rising = "told"
turning = "told"
crouched = "told"
aim = "told"                                    # Degrees up to what `turns.at` names.

# Arms, chest and head alone, while the legs walk: `play_once_on("arms", "wave", 0.15)`.
[layers.arms]
mask = ["spine"]
steady = true                                   # They point where their clip does, whatever the hips do to walk.
"""

GROUND = """
# --- On foot. Good speeds: walk 1.6, run 4, sprint 6 metres per second, 1.2 when crouched.

[states.ground]
blend = "side"
blend_y = "ahead"
pace = ["side", "ahead"]
[states.ground.clips]                           # At which speed to the right and to the front each clip is shown.
{idle} = [0, 0]
{walk} = [0, 1.2]
run = [0, 3]
sprint = [0, 5.6]
walk_back = [0, -0.9]
run_back = [0, -2.6]
walk_left = [-1.2, 0]
run_left = [-2.8, 0]
walk_right = [1.2, 0]
run_right = [2.8, 0]

[states.crouch]                                 # While the collider is lower than it was.
blend = "side"
blend_y = "ahead"
pace = ["side", "ahead"]
[states.crouch.clips]
crouch = [0, 0]
crouch_walk = [0, 0.7]
crouch_walk_back = [0, -0.7]
crouch_walk_left = [-0.7, 0]
crouch_walk_right = [0.7, 0]

[[transitions]]
from = ["ground", "land"]
to = "crouch"
when = "crouched"
fade = 0.15
[[transitions]]
from = "crouch"
to = "ground"
when = "not crouched"
fade = 0.15

# --- In the air

[states.jump]
clip = "jump"
once = true
then = "fall"
[states.fall]                                   # Poses for going up, the top and falling, then those of a runner.
blend = "rising"
blend_y = "ahead"
[states.fall.clips]
leap = [3, 0]
hover = [0, 0]
fall = [-5, 0]
bound_up = [3, 3.5]
bound = [0, 3.5]
bound_down = [-5, 3.5]
[states.land]
clip = "land"
once = true
then = "ground"

[[transitions]]
from = ["ground", "crouch", "land"]
to = "jump"
when = "not grounded and rising > 1"
fade = 0.06
[[transitions]]                                 # A step down is no fall.
from = ["ground", "crouch", "land"]
to = "fall"
when = "not grounded and rising < -2.5"
fade = 0.25
[[transitions]]                                 # Who runs goes on running.
from = ["jump", "fall"]
to = "ground"
when = "grounded and speed > 1 and time > 0.1"
fade = 0.12
[[transitions]]
from = ["jump", "fall"]
to = "land"
when = "grounded and time > 0.1"
fade = 0.06
[[transitions]]
from = "land"
to = "ground"
when = "speed > 0.5"
fade = 0.15

# --- Out of the way. The game moves the body: about 7 metres per second as long as `safe` lasts.

"""


def table(**rules):
    """Lines of a table, where a value is written as TOML."""
    def text(value):
        if isinstance(value, bool):
            return str(value).lower()
        if isinstance(value, str):
            return f'"{value}"'
        if isinstance(value, dict):
            return "{ " + ", ".join(f"{key} = {text(v)}" for key, v in value.items()) + " }"
        if isinstance(value, (list, tuple)):
            return "[" + ", ".join(text(v) for v in value) + "]"
        return str(value)
    return "".join(f"{key} = {text(value)}\n" for key, value in rules.items())


# These clips turn or move the body, and the next one goes on from there: `sleep` lies as `lie_down` ends.
CARRY = ("slide slide_up strike_2 thrust spin two_strike_2 two_thrust punch_2 bow_draw bow_shoot cast_long knocked "
         "die die_back rise rise_back sit_down sit_up lie_down wake taunt "
         "skeleton_die skeleton_rise skeleton_wake skeleton_spawn").split()


def state(name, clip=None, clip_rules=None, note="", **rules):
    """A movement that is played once and leads back to the ground, unless the rules say something else."""
    clip = clip or name
    given = dict(clip=clip, once=True, then="ground") | rules
    given = {key: value for key, value in given.items() if value is not None}
    head = f"[states.{name}]" + (" " * max(48 - len(name) - 9, 1) + "# " + note if note else "")
    text = f"{head}\n{table(**given)}"
    if clip in CARRY:
        clip_rules = dict(root="keep") | (clip_rules or {})
    return text + (f"[clips.{clip}]\n{table(**clip_rules)}" if clip_rules else "")


def blow(name, clip, hit, cancel, **rules):
    """`cancel`: from when on the next blow, a dodge or a step can follow."""
    length = CLIPS[clip]
    event = "swing_heavy" if clip in HEAVY else "swing"
    return state(name, clip, dict(windows={"hit": list(hit), "cancel": [cancel, length]},
                                  events={event: round(hit[0] - 0.03, 2)}), walk=0, **rules)


# How long the clips are, in seconds.
CLIPS = dict(strike=1.0, strike_2=1.22, strike_3=1.13, heavy=1.05, thrust=0.9, spin=1.11, bash=0.75,
             two_strike=0.8, two_strike_2=0.8, two_chop=1.15, two_thrust=0.95, two_spin=1.6, two_whirl=0.66,
             dual_strike=0.8, dual_strike_2=1.1, dual_thrust=0.8, punch=0.7, punch_2=0.82, kick=0.72)

# Those that sound like an axe or a great sword.
HEAVY = ("heavy", "two_chop", "two_spin", "two_whirl")

DODGES = "".join(state(name, clip_rules=dict(root="lock", windows={"safe": [0.02, 0.3], "cancel": [0.28, 0.4]}))
                 for name in ("dodge", "dodge_back", "dodge_left", "dodge_right"))
DODGES += state("roll", clip_rules=dict(root="lock", windows={"safe": [0.04, 0.46], "cancel": [0.5, 0.85]}),
                note="Goes 3 metres in half a second.")
DODGES += """[[transitions]]                                 # Who goes on afterwards does not stand up first.
from = "roll"
to = "ground"
when = "speed > 1 and time > 0.5"
fade = 0.12
[[transitions]]
from = ["dodge", "dodge_back", "dodge_left", "dodge_right"]
to = "ground"
when = "speed > 1 and time > 0.3"
fade = 0.12
"""

ELSEWHERE = """
# --- Where nobody walks. The game moves the body and says when: `play("climb", 0.2)`, later `play("ground", 0.2)`.

[states.slide]                                  # Goes on as `slide_on` until `play("slide_up", 0.1)` or a slow end.
clip = "slide"
once = true
then = "slide_on"
[clips.slide]
root = "keep"
[states.slide_on]
clip = "slide_on"
[states.slide_up]
clip = "slide_up"
once = true
then = "ground"
[clips.slide_up]
root = "keep"
[[transitions]]
from = "slide_on"
to = "slide_up"
when = "speed < 1.5"
fade = 0.1
[states.push]                                   # Hands on something 0.6 metres ahead. About 0.7 metres per second.
blend = "ahead"
pace = "ahead"
clips = { push_idle = 0, push = 0.3 }
[clips.push]
gait = true
[states.crawl]
clip = "crawl"
[states.swim]                                   # The surface is 0.9 metres above the feet of the character.
blend = "speed"
clips = { swim_idle = 0, swim = 0.8 }
[states.climb]                                  # The wall is 0.35 metres ahead. A round is two rungs of 0.3.
blend = "rising"
pace = "rising"
clips = { climb_down = -0.3, climb_hold = 0, climb = 0.3 }
[clips.climb]
gait = true
pace = 0.75
[clips.climb_down]
gait = true
pace = 0.75
[states.hang]                                   # The edge is 1.15 metres above the feet, and 0.25 ahead.
clip = "hang"
[states.pull_up]                                # The game moves the body: 1.15 metres up from 0.05 to 0.55 seconds, and
clip = "pull_up"                                # 0.45 ahead from 0.4 to 0.8. Then it stands on the edge.
once = true
then = "ground"
"""


def hurt(die, die_back, rise, rise_back):
    return ("""
# --- Hurt. `play_once_on("arms", "hurt", 0.05)` lets the legs go on. `stand_up("rise", 0.3)` ends a death.

""" + state("hurt", clip_rules=dict(windows={"cancel": [0.22, 0.66]}))
            + state("hurt_hard", clip_rules=dict(windows={"cancel": [0.5, 0.86]}), walk=0)
            + state("knocked", stays=True, then=None, note="Flung on the back. `stand_up(\"rise_back\", 0.1)`.")
            + state("die", die, stays=True, then=None) + state("die_back", die_back, stays=True, then=None)
            + state("rise", rise, walk=0) + (state("rise_back", rise_back, walk=0)))


BARE = ("\n# --- With bare hands\n\n" + blow("punch", "punch", (0.16, 0.3), 0.36)
        + blow("punch_2", "punch_2", (0.19, 0.31), 0.42) + blow("kick", "kick", (0.18, 0.34), 0.42))

REST = """
# --- Rest: `play("sit", 0.2)`, and later `play("sit_up", 0.2)`. The same with `sit_floor`.
# A chair is 0.45 metres high and right behind the figure.

"""
for name, first, held in (("sit", "sit_down", "sitting"), ("sit_floor", "sit_floor_down", "sitting_floor")):
    REST += state(name, first, then=held, walk=0) + state(held, name, once=None, then=None, walk=0)
    REST += state(f"{name}_up", walk=0)
SLEEP = (state("sleep", "lie_down", then="sleeping", walk=0)
         + state("sleeping", "sleep", once=None, then=None, walk=0) + state("wake", walk=0))

DEEDS = """
# --- Work and other deeds. Those that nothing leads out of go on until the game says `play("ground", 0.2)`.

"""
DEEDS += state("pick_up", clip_rules=dict(events={"take": 0.5}), walk=0)
DEEDS += state("interact", clip_rules=dict(events={"touch": 0.45}), walk=0)
DEEDS += state("open", clip_rules=dict(events={"touch": 0.6}), walk=0)
DEEDS += state("drink", clip_rules=dict(events={"drink": 0.6}))
DEEDS += state("throw", clip_rules=dict(windows={"release": [0.32, 0.37], "cancel": [0.5, 0.95]}))
DEEDS += """[states.carry]                                  # `play_on("arms", "carry", 0.2)`, `stop_on("arms", 0.2)`.
clip = "carry"
layer = "arms"
"""
for name, moments in (("dig", [0.45]), ("chop", [0.35]), ("mine", [0.2, 2.05]), ("hammer", [0.12, 1.45]),
                      ("saw", [0.1, 0.45]), ("water", [1.4]), ("fish", None)):
    DEEDS += state(name, once=None, then=None, walk=0, clip_rules=dict(events={"work": moments}) if moments else None)
DEEDS += state("plant", clip_rules=dict(events={"work": 1.3}), walk=0)
DEEDS += state("harvest", clip_rules=dict(events={"take": 1.1}), walk=0)
DEEDS += state("fish_cast", clip_rules=dict(events={"swing": 0.95}), walk=0, then="fish")
DEEDS += state("fish_reel", once=None, then=None, walk=0) + state("fish_catch", walk=0)

SAY = """
# --- With others. While walking: `play_once_on("arms", "yes", 0.15)`.

"""
SAY += "".join(state(name) for name in ("wave", "cheer", "yes", "no")) + state("taunt", walk=0)
SAY += "".join(state(name, once=None, then=None) for name in ("talk", "wait", "dance"))


def shield(block="block", blocked="blocked"):
    return f"""
# --- In the way of a blow, with the arms alone: `play_on("arms", "block", 0.1)` until `stop_on("arms", 0.15)`, and
# `play_on("arms", "blocked", 0.05)` when it is hit, which goes back by itself.

[states.block]
clip = "{block}"
layer = "arms"
[states.blocked]
clip = "{blocked}"
layer = "arms"
once = true
then = "block"
"""


SHIELD = shield() + state("parry", clip_rules=dict(windows={"parry": [0.03, 0.28], "cancel": [0.3, 0.83]}),
                          layer="arms", then="none")
SHIELD += state("block_broken", walk=0) + blow("bash", "bash", (0.16, 0.28), 0.4)
CHAIN = "\n# --- {}. The next blow of the chain may begin when `cancel` opens, with a fade of 0.08.\n\n"
ONE = (CHAIN.format("With one hand")
       + blow("strike", "strike", (0.17, 0.28), 0.32) + blow("strike_2", "strike_2", (0.18, 0.32), 0.4)
       + blow("strike_3", "strike_3", (0.31, 0.45), 0.65) + blow("heavy", "heavy", (0.42, 0.52), 0.72)
       + blow("thrust", "thrust", (0.17, 0.3), 0.42) + blow("spin", "spin", (0.11, 0.57), 0.71))
TWO = (CHAIN.format("With both hands")
       + blow("strike", "two_strike", (0.2, 0.31), 0.42) + blow("strike_2", "two_strike_2", (0.17, 0.28), 0.4)
       + blow("strike_3", "two_chop", (0.36, 0.55), 0.75) + blow("heavy", "two_spin", (0.43, 0.9), 1.1)
       + blow("thrust", "two_thrust", (0.21, 0.33), 0.48) + blow("spin", "two_whirl", (0.05, 0.62), 0.5))
BOTH = (CHAIN.format("With a short weapon in each hand")
        + blow("strike", "dual_strike", (0.18, 0.4), 0.45) + blow("strike_2", "dual_thrust", (0.18, 0.32), 0.45)
        + blow("strike_3", "dual_strike_2", (0.26, 0.42), 0.6) + blow("heavy", "heavy", (0.42, 0.52), 0.72)
        + blow("thrust", "dual_thrust", (0.18, 0.32), 0.45) + blow("spin", "spin", (0.11, 0.57), 0.71))


def hold(clip, bones):
    return f"""
[layers.armed]                                  # The hands stay on what they hold, unless a movement needs them. `arms`
mask = {bones}         # covers this layer.
start = "hold"
during = ["ground", "crouch", "jump", "fall", "land"]
[states.hold]
clip = "{clip}"
layer = "armed"
"""


ARMS = '["upperarm.l", "upperarm.r"]'


def shots(kind, title, draw):
    text = f"\n# --- {title}\n\n"
    if draw:
        # When an arrow is in the hand, and when the hand pulls the string.
        text += state("draw", f"{kind}_draw", dict(windows={"arrow": [0.25, 1.0], "string": [0.64, 1.0]}), layer="arms",
                      then="aim", pitch="aim")
    text += state("aim", f"{kind}_aim", layer="arms", pitch="aim", once=None, then=None)
    text += state("shoot", f"{kind}_shoot", dict(windows={"release": [0.0, 0.05], "cancel": [0.3, SHOOT[kind]]}),
                  layer="arms", then="none" if draw else "aim", pitch="aim")
    return text + ("" if draw else state("reload", f"{kind}_reload", layer="arms", then="aim"))


SHOOT = dict(bow=0.7, rifle=0.6, pistol=0.6)


def play(name, about, more, *parts, own=SLEEP, idle="idle", walk="walk", die="die", die_back="die_back", rise="rise",
         rise_back="rise_back"):
    """Its own first, then what all persons can do."""
    text = HEAD.format(about=about, more=more) + GROUND.format(idle=idle, walk=walk) + DODGES + "".join(parts) + BARE
    text += hurt(die, die_back, rise, rise_back) + ELSEWHERE + REST + own + DEEDS + SAY
    seen = set()                                # Two states can share a clip, whose rules stand there once.
    text = re.sub(r"\[clips\.(\w+)\]\n(?:\w.*\n)*",
                  lambda rules: "" if rules[1] in seen else seen.add(rules[1]) or rules[0], text)
    open(f"{sys.argv[1]}/{name}.toml", "w").write(text)


FISTS = ("\n# --- Blows without a weapon for it\n\n" + blow("strike", "punch", (0.16, 0.3), 0.36)
         + blow("strike_2", "punch_2", (0.19, 0.31), 0.42) + blow("strike_3", "kick", (0.18, 0.34), 0.42))
HANDS = ('What a hand holds is an entity with the figure as its `parent` and `attached.bone = "handslot.r"`, or\n'
         '# `handslot.l`.')
AIMS = ('`play_on("arms", "aim", 0.15)`, `play_on("arms", "shoot", 0.03)`, `stop_on("arms", 0.2)`. For a gun that\n'
        '# points along its Z: `attached.rotation = [0, 90, 0]`.')
play("adventurer", "Anybody: works, talks, and strikes with what is in the right hand.",
     '`animator = { model = "dummy.glb", graph = "adventurer" }`', ONE)
play("fighter", "Somebody with a sword in the right hand and a shield in the left.", HANDS, ONE, SHIELD)
play("brute", "Somebody with a large weapon in both hands.",
     'The weapon has the figure as its `parent` and `attached = { bone = "handslot.r", second = "handslot.l" }`.',
     hold("two_idle", ARMS), TWO, shield("two_block", "two_blocked"), idle="two_idle")
play("rogue", "Somebody with a dagger in each hand.", HANDS, BOTH, shield())
play("archer", "Somebody with a bow in the left hand.",
     '`play_on("arms", "draw", 0.1)` draws and aims, `play_on("arms", "shoot", 0.03)` lets go.',
     hold("bow_hold", '["upperarm.l"]              '), shots("bow", "The bow", True), FISTS)
play("gunner", "Somebody with a rifle in both hands.", AIMS, hold("rifle_hold", ARMS),
     shots("rifle", "The rifle", False), FISTS)
play("pistol", "Somebody with a pistol in the right hand.", AIMS, shots("pistol", "The pistol", False), FISTS)
play("caster", "Somebody with a staff in the right hand.",
     '`play_once_on("arms", "cast", 0.1)`: the spell leaves at `release`. `stop_on("armed", 0.2)` for a bare hand.',
     hold("staff_hold", '["upperarm.r"]              '), "\n# --- Spells\n\n",
     state("cast", clip_rules=dict(windows={"release": [0.08, 0.13], "cancel": [0.35, 0.93]})),
     state("cast_long", clip_rules=dict(windows={"release": [0.92, 0.97], "cancel": [1.2, 1.7]}), walk=0),
     state("summon", clip_rules=dict(windows={"release": [1.52, 1.57], "cancel": [1.9, 2.5]}), walk=0),
     state("casting", once=None, then=None, note="As long as a ray or a shield of light goes on."),
     state("cast_raise", walk=0), TWO)
play("skeleton", "Somebody who is dead already.",
     '`play("spawn", 0)` comes out of the ground, `die` falls apart, `stand_up("rise", 0.1)` puts it together.',
     ONE, SHIELD, "\n# --- Its own\n\n", state("spawn", "skeleton_spawn", walk=0),
     state("wake", "skeleton_wake", walk=0, note="From the ground, where it lay like dead."), own="",
     idle="skeleton_idle", die="skeleton_die", die_back="skeleton_die", rise="skeleton_rise", rise_back="skeleton_rise")
