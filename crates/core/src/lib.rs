//! Motor do Resina Studio: geometria, escavação, escoamento, fatiamento e CTB.
pub mod cli;
pub mod ctb;
pub mod grid;
pub mod hollow;
pub mod islands;

pub mod library;
pub mod mesh;
pub mod page;
pub mod render;
pub mod session;
pub mod slicer;

pub type Result<T> = std::result::Result<T, String>;
