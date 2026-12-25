//! Somebody in space whom the player sees from above: walks as the keys point on the screen, and looks where the pointer
//! or the right stick is. With `clicks` it also goes where the player clicks, around everything that is in the way.
use super::legs::{self, Legs, Want};
use agentengine_game::nav::Goal;
use agentengine_game::prelude::*;
use agentengine_game::{Device, Toward};

// Not every game needs all of them.
#[allow(unused_imports)]
pub use super::legs::{Doing, Told, What, hurt_by_falls, knock, show};

/// Somebody who walks as the camera looks, which has a `rig` of the kind `top` with it as the target. Its entity has a
/// `character` too, and a figure with `turns`, or a prefab with all of that such as `ranger`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct TopDown {
    /// The one that the player moves.
    pub player: bool,
    /// What it wants in this tick. The step takes it, so write it in each tick for as long as it goes on.
    #[reflect(live)]
    pub wish: Wish,
    /// How it walks, runs, jumps, crouches and dodges.
    pub legs: Legs,
    /// It looks at the pointer, or where the right stick points. Otherwise always where it goes.
    pub aims: bool,
    /// How far the camera goes towards the pointer at most, in metres. 0 stays above the player.
    #[reflect(min = 0)]
    pub ahead: f32,
    /// How much of the way to the pointer that is.
    #[reflect(min = 0, max = 0.8)]
    pub leans: f32,
    /// How high over its feet it aims, in metres: where a shot leaves the hand.
    pub hand: f32,
    /// The player can click where it should go. `step` needs `step.navigate` before it then.
    pub clicks: bool,
    /// Where it looks at the moment, if that is not where it goes.
    #[reflect(live)]
    pub at: Option<Vec3>,
}

impl Default for TopDown {
    fn default() -> Self {
        Self {
            player: false,
            wish: Wish::default(),
            legs: Legs::default(),
            aims: true,
            ahead: 2.5,
            leans: 0.25,
            hand: 1.1,
            clicks: false,
            at: None,
        }
    }
}

/// What somebody wants in one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Wish {
    /// Where to, in the world. With a length of 1 it runs, and below 0.6 it walks.
    pub way: Vec3,
    /// The button is down. The longer it is held, the higher the jump.
    pub jump: bool,
    pub sprint: bool,
    /// Walks, even if `way` is long.
    pub slow: bool,
    pub crouch: bool,
    /// Out of the way: where it goes, or back if it stands.
    pub dodge: bool,
    /// One press of `crouch` or `sprint` is enough: it crouches until the next one, and sprints until it stands. So it is
    /// with a pad.
    pub stays: bool,
    /// Looks at this place of the world.
    pub at: Option<Vec3>,
    /// Goes there by itself from now on, until `way` or another place says something else. Only with `clicks`.
    pub to: Option<Vec3>,
}

/// Adds the keys, except for those that the game has already: `right`, `ahead`, `jump`, `sprint`, `slow`, `crouch`,
/// `dodge`, `go` for a click, and `aim right` and `aim ahead` for the right stick.
pub fn keys(bindings: &mut Bindings) {
    legs::keys(bindings);
    if !bindings.actions().contains_key("go") {
        bindings.action("go", ["mouse right"]).label("go", "Go there");
    }
    for (name, stick, label) in
        [("aim right", "pad right x", "Look left/Look right"), ("aim ahead", "pad right y", "Look back/Look ahead")]
    {
        if !bindings.axes().contains_key(name) {
            bindings.axis(name, [stick]).label(name, label);
        }
    }
}

impl Wish {
    /// What the keys, the pointer and the pad say. `None` if that is nothing, or if nobody is the `player`.
    pub fn read(world: &World, input: &Controls) -> Option<Self> {
        let (who, own) = world.all::<TopDown>().find(|(_, own)| own.player)?;
        let feet = legs::feet(world, who);
        let height = feet.y() + f64::from(own.hand);
        let stick = input.vector("aim right", "aim ahead");
        // Without a mouse the pointer lies in the corner.
        let pointed = input.device() == Device::Keyboard && input.pointer() != Vec2::ZERO;
        let at = match () {
            () if !own.aims => None,
            () if stick.length() > 0.3 => {
                Some(feet + Vec3::UP * f64::from(own.hand) + View::of(world).along(stick.normalized()) * 8.)
            }
            () if pointed => input.ground(height),
            () => None,
        };
        let to = if own.clicks && input.held("go") { input.ground(feet.y()) } else { None };
        let Want { way, jump, sprint, slow, crouch, dodge, stays, .. } = legs::read(world, input);
        let wish = Self { way, jump, sprint, slow, crouch, dodge, stays: false, at, to };
        (wish != Self::default()).then_some(Self { stays, ..wish })
    }
    /// To whoever is the `player`.
    pub fn give(self, world: &mut World) {
        world.each::<&mut TopDown>(|_, own| {
            if own.player {
                own.wish = self;
            }
        });
    }
}

/// Once in each `step`, before `step.physics`. It tells what has happened, for [`show`] and for the rules of the game.
pub fn step<C>(world: &mut World, step: &mut Step<C>) -> Told {
    let mut told = Told::default();
    if step.is_frozen(world) {
        return told;
    }
    for who in world.having::<(&TopDown, &Character)>() {
        // Nobody else looks at it meanwhile.
        let Some(mut own) = world.get_mut::<TopDown>(who).map(std::mem::take) else { continue };
        let Wish { mut way, jump, sprint, slow, crouch, dodge, stays, at, to } = std::mem::take(&mut own.wish);
        own.at = at;
        let mut most = None;
        if own.clicks
            && let Some(there) = walk_to(world, who, &own.legs, way != Vec3::ZERO || dodge || jump, to)
        {
            (way, most) = (there.normalized(), Some(there.length() as f32));
            // It looks where it goes.
            own.at = None;
        }
        legs::look(world, who, own.at.map_or(Toward::Walk, Toward::Point));
        let want = Want { way, jump, sprint, slow, crouch, dodge, stays, most };
        legs::go(world, step, who, &mut own.legs, &want, &mut told);
        if own.player {
            let feet = legs::feet(world, who);
            let to = own.at.map_or(Vec3::ZERO, |at| Vec3::new(at.x - feet.x, 0., at.z - feet.z));
            let offset = (to * f64::from(own.leans)).limit_length(own.ahead.into());
            world.each::<&mut Rig>(|_, rig| {
                if rig.target == Some(who) && rig.kind == RigKind::Top {
                    rig.offset = offset;
                }
            });
        }
        if let Some(place) = world.get_mut::<TopDown>(who) {
            *place = own;
        }
    }
    told
}

/// The velocity on the way to where the player has clicked, or `None` if it is not on one.
fn walk_to(world: &mut World, who: Entity, legs: &Legs, ends: bool, to: Option<Vec3>) -> Option<Vec3> {
    if !world.has::<Walker>(who) {
        world.insert(who, Walker { moves: false, reach: 0.15, approach: true, ..Walker::default() });
    }
    let walker = world.get_mut::<Walker>(who)?;
    (walker.speed, walker.acceleration) = (legs.run, legs.brake);
    if ends {
        walker.goal = None;
        return None;
    }
    if let Some(to) = to {
        walker.goal = Some(Goal::Point(to));
    }
    (walker.goal.is_some() && walker.wanted.length() > 0.05).then_some(walker.wanted)
}

pub fn types(types: &mut Types) {
    types.add::<TopDown>();
}
