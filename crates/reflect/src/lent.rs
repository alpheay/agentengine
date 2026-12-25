//! Copies in memory, in which large parts change hands as they are.
//!
//! A copy goes the way of a save, so that what is not a part of the state is missing in it too. But triangles and
//! whatever was computed from them would then be written, read and computed again, many times a second for tools that
//! look into the future of a game.
use crate::{Reader, Reflect, Value, finish, json};
use agentengine_core::Result;
use std::any::Any;
use std::cell::RefCell;

thread_local! {
    /// What the copy that is being made has been given so far.
    static LENT: RefCell<Option<Vec<Option<Box<dyn Any>>>>> = const { RefCell::new(None) };
}
/// In the place of what was lent.
const KEY: &str = "lent";

/// Gives back what was there before, also when a type panics.
struct Open(Option<Vec<Option<Box<dyn Any>>>>);

impl Drop for Open {
    fn drop(&mut self) {
        LENT.set(self.0.take());
    }
}

/// The same state once more: like [`load_with`](crate::load_with) after [`save`](crate::save), without the text and
/// with what the parts [`lend`].
pub fn copy_with<T: Reflect>(state: &T, reader: Reader) -> Result<(T, Vec<String>)> {
    let _open = Open(LENT.replace(Some(Vec::new())));
    let value = state.to_save();
    finish(&value, reader)
}

/// For `to_save` of something large whose clone goes on exactly like one that was saved and loaded. While a copy is
/// made it keeps a clone and answers what stands for it, which [`lent`] takes back in `from_value`. Else it does
/// nothing.
pub fn lend<T: Any + Clone>(item: &T) -> Option<Value> {
    LENT.with_borrow_mut(|all| {
        let all = all.as_mut()?;
        all.push(Some(Box::new(item.clone())));
        Some(json!({ KEY: all.len() - 1 }))
    })
}

/// See [`lend`].
pub fn lent<T: Any>(value: &Value) -> Option<T> {
    let place = value.as_object().filter(|map| map.len() == 1)?.get(KEY)?.as_u64()? as usize;
    LENT.with_borrow_mut(|all| all.as_mut()?.get_mut(place)?.take()?.downcast().ok().map(|item| *item))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, Part, Shape, Shapes, StateHash, load, save};

    /// It counts how often it was made from its numbers.
    #[derive(Clone)]
    struct Large(u32);

    impl Reflect for Large {
        fn part_kind(&self) -> Kind {
            Kind::Leaf
        }
        fn to_value(&self) -> Value {
            self.0.into()
        }
        fn to_save(&self) -> Value {
            lend(self).unwrap_or_else(|| self.to_value())
        }
        fn hash_state(&self, _: &mut StateHash) {}
        fn each_part(&self, _: &mut dyn FnMut(Part<'_>)) {}
        fn set_at(&mut self, _: &[&str], _: &Value, _: &mut Reader) {}
        fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
            lent(value).or_else(|| Some(Self(u32::from_value(value, reader)? + 1)))
        }
        fn describe(_: &mut Shapes) -> Shape {
            Shape::Any
        }
    }

    #[test]
    fn a_copy_takes_over_what_is_lent_and_a_save_does_not() {
        let state = (vec![Large(1), Large(5)], 7_u32);
        let (copy, notes) = copy_with(&state, Reader::tolerant()).unwrap();
        assert_eq!((copy.0[0].0, copy.0[1].0, copy.1, notes.len()), (1, 5, 7, 0));
        let (loaded, _) = load::<(Vec<Large>, u32)>(&save(&state)).unwrap();
        assert_eq!((loaded.0[0].0, loaded.0[1].0), (2, 6));
        // Nothing stays behind, and a file cannot ask for it.
        assert!(lend(&1_u8).is_none() && lent::<Large>(&json!({ KEY: 0 })).is_none());
    }
}
