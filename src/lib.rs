//! `cli` and `commands` talk to the terminal and to files.
//! The other modules only transform data and do no input or output.

pub mod cli;
mod commands;
pub mod model;
pub mod parser;
pub mod prune;
pub mod rewrite;
pub mod summary;
