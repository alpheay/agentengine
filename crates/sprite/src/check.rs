use crate::{Art, Shape2, Sprite, SpriteAnimation, Text2, Tilemap};
use agentengine_reflect::{Reflect, closest};
use agentengine_world::World;

/// Everything that a world wants to show and cannot: images that are missing, frames, clips, tiles and
/// fonts that do not exist. Each with a way to correct it. Empty is good.
///
/// Call it after loading and in tests. Nothing of this stops the game: what is missing is a pink and
/// black board, and an animation that does not exist stands still.
pub fn problems(world: &World, art: &Art) -> Vec<String> {
    let mut found = Vec::new();
    for (entity, animation) in world.all::<SpriteAnimation>() {
        let label = world.label(entity);
        let Some(sprite) = world.get::<Sprite>(entity) else {
            found.push(format!("`{label}` has a sprite_animation but no sprite"));
            continue;
        };
        let picture = art.get(&sprite.image);
        if picture.clip(&animation.clip).is_none() && art.load(&sprite.image).is_ok() {
            let advice = closest(&animation.clip, picture.clips());
            let advice = if advice.is_empty() { "the sheet of the image has no clips".into() } else { advice };
            found.push(format!("`{label}` plays `{}`, which {} does not have: {advice}", animation.clip, sprite.image));
        }
    }
    for (entity, sprite) in world.all::<Sprite>() {
        if let (true, Err(fault)) = (sprite.image.is_empty(), art.load("")) {
            found.push(format!("the sprite of `{}`: {fault}", world.label(entity)));
        }
        // The fault of an image that is missing comes from the art.
        let Ok(picture) = art.load(&sprite.image) else { continue };
        if sprite.region.is_none() && picture.number(&sprite.frame).is_none() {
            let (frame, count) = (sprite.frame.to_value(), picture.frames().len());
            found.push(format!("`{}` shows frame {frame} of {}, which has {count}", world.label(entity), sprite.image));
        }
    }
    for (entity, shape) in world.all::<Shape2>() {
        if let Some(problem) = shape.form.problem() {
            found.push(format!("the shape2 of `{}` cannot be seen: {problem}", world.label(entity)));
        }
    }
    for (entity, map) in world.all::<Tilemap>() {
        let label = world.label(entity);
        found.extend(map.problems(art).into_iter().map(|problem| format!("the tilemap of `{label}`: {problem}")));
    }
    let mut letters = art.letters();
    for (entity, text) in world.all::<Text2>() {
        found.extend(letters.problem(&text.font).map(|p| format!("the text2 of `{}`: {p}", world.label(entity))));
    }
    drop(letters);
    let mut all: Vec<String> = art.problems().iter().map(ToString::to_string).collect();
    all.append(&mut found);
    all
}
