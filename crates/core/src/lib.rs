//! Foundation shared by every crate: maths, ids, fixed-step time, jobs and errors.
mod closest;
pub mod fault;
pub mod jobs;
pub mod math;
pub mod sheet;
pub mod table;
pub mod time;

pub use closest::closest;
pub use fault::{Fault, Result};
pub use math::*;
pub use table::{Reload, Table};
pub use time::Tick;
