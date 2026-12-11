//! Colonists ask the player for things for a real reason (#682): data-file request kinds, answers,
//! promises with a deadline and a log. Later kinds (food, buildings, direction) only add data files,
//! conditions and goals.

pub mod book;
pub mod def;
pub mod direction;
pub mod measure;
pub mod run;
pub mod ui;

#[cfg(test)]
mod direction_tests;
#[cfg(test)]
mod tests;

pub use book::RequestBook;
pub use def::Registry;
pub use run::{RequestRt, Signal};
