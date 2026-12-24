//! `cli` e `commands` conversam com o terminal e com os arquivos.
//! Os outros módulos só transformam dados e não fazem entrada nem saída.

pub mod cli;
mod commands;
pub mod model;
pub mod parser;
pub mod prune;
pub mod rewrite;
pub mod summary;
