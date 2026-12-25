//! Somebody whom the player moves and sees from behind, or from anywhere else: the body turns to where it goes, and
//! while it aims or has a foe it looks there and steps sideways and backwards.
use super::legs::{self, Legs, Spring, Want};
use agentengine_game::Toward;
use agentengine_game::prelude::*;

// Not every game needs all of them.
#[allow(unused_imports)]
pub use super::legs::{Doing, Told, What, hurt_by_falls, knock, show};

/// Somebody who walks as the camera looks. Its entity has a `character` too, and a figure with `turns`, or a prefab with
/// all of that such as `knight`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct ThirdPerson {
    /// The one that the player moves.
    pub player: bool,
    /// What it wants in this tick. The step takes it, so write it in each tick for as long as it goes on.
    #[reflect(live)]
    pub wish: Wish,
    /// How it walks, runs, jumps, crouches and dodges.
    pub legs: Legs,
    /// It always looks where the camera looks, as in a game with guns. Otherwise only while it aims.
    pub faces: bool,
    /// How fast it goes while it aims, in metres per second.
    #[reflect(min = 0)]
    pub aim_speed: f32,
    /// How much larger the picture is then. 1 is as always.
    #[reflect(min = 0.05)]
    pub aim_zoom: f32,
    /// Whom it looks at and circles around, until this is `null` again.
    pub foe: Option<Entity>,
    /// It aims at the moment.
    #[reflect(live)]
    pub aims: bool,
    #[reflect(memory)]
    pub bow: Bow,
}

/// How much lower the camera is while a [`ThirdPerson`] crouches, so that it fits below a roof too.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Bow {
    pub low: Spring,
    /// The `height` that the rig had before, if it is lower now.
    pub usual: Option<Usual>,
}
/// The `height` of a rig.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Usual {
    pub height: Option<f32>,
}

impl Default for ThirdPerson {
    fn default() -> Self {
        Self {
            player: false,
            wish: Wish::default(),
            legs: Legs::default(),
            faces: false,
            aim_speed: 2.6,
            aim_zoom: 1.4,
            foe: None,
            aims: false,
            bow: Bow::default(),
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
    /// Looks where the camera looks, and nearer.
    pub aim: bool,
    /// Looks at this place of the world instead.
    pub at: Option<Vec3>,
}

/// Adds the keys, except for those that the game has already: `right`, `ahead`, `jump`, `sprint`, `slow`, `crouch`,
/// `dodge` and `aim`.
pub fn keys(bindings: &mut Bindings) {
    legs::keys(bindings);
    if !bindings.actions().contains_key("aim") {
        bindings.action("aim", ["mouse right", "pad left trigger"]).label("aim", "Aim");
    }
}

impl Wish {
    /// What the keys and the pad say. `None` if that is nothing, or if nobody is the `player`.
    pub fn read(world: &World, input: &Controls) -> Option<Self> {
        world.all::<ThirdPerson>().find(|(_, own)| own.player)?;
        let Want { way, jump, sprint, slow, crouch, dodge, stays, .. } = legs::read(world, input);
        let wish = Self { way, jump, sprint, slow, crouch, dodge, stays: false, aim: input.held("aim"), at: None };
        (wish != Self::default()).then_some(Self { stays, ..wish })
    }
    /// To whoever is the `player`.
    pub fn give(self, world: &mut World) {
        world.each::<&mut ThirdPerson>(|_, own| {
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
    for who in world.having::<(&ThirdPerson, &Character)>() {
        // Nobody else looks at it meanwhile.
        let Some(mut own) = world.get_mut::<ThirdPerson>(who).map(std::mem::take) else { continue };
        let wish = std::mem::take(&mut own.wish);
        own.aims = wish.aim || wish.at.is_some();
        own.foe = own.foe.filter(|foe| world.contains(*foe));
        let at = match (wish.at, own.foe) {
            (Some(at), _) => Toward::Point(at),
            (None, Some(foe)) if !own.aims => Toward::Entity(foe),
            _ if own.aims || own.faces => Toward::Camera,
            _ => Toward::Walk,
        };
        // It turns to where it goes when it sprints or slides, whomever it looks at.
        let turned = own.legs.notes.sprints && own.legs.doing == Doing::Sprint || own.legs.notes.slides;
        legs::look(world, who, if turned && !own.aims { Toward::Walk } else { at });
        let Wish { way, jump, sprint, slow, crouch, dodge, stays, .. } = wish;
        let most = own.aims.then_some(own.aim_speed);
        let want = Want { way, jump, sprint, slow, crouch, dodge, stays, most };
        legs::go(world, step, who, &mut own.legs, &want, &mut told);
        if own.player {
            follow(world, who, &mut own);
        }
        if let Some(place) = world.get_mut::<ThirdPerson>(who) {
            *place = own;
        }
    }
    told
}

/// What the camera does for it: nearer while it aims, and lower while it crouches.
fn follow(world: &mut World, who: Entity, own: &mut ThirdPerson) {
    let lowered = world.get::<Character>(who).is_some_and(|body| body.crouch.is_some() || body.tall.is_some());
    let zoom = if own.aims { own.aim_zoom } else { 1. };
    let Bow { low, usual } = &mut own.bow;
    let down = low.go(if lowered { 0.85 } else { 0. }, 0.12);
    let is_up = !lowered && down < 0.002;
    world.each::<&mut Rig>(|_, rig| {
        if rig.target != Some(who) || rig.kind != RigKind::Behind {
            return;
        }
        // It gets there softly by itself.
        rig.zoom = zoom;
        if is_up {
            if let Some(usual) = usual.take() {
                rig.height = usual.height;
            }
            return;
        }
        let usual = usual.get_or_insert(Usual { height: rig.height });
        rig.height = Some(usual.height.unwrap_or(1.6) - down);
    });
    if is_up {
        *low = Spring::default();
    }
}

pub fn types(types: &mut Types) {
    types.add::<ThirdPerson>();
}
