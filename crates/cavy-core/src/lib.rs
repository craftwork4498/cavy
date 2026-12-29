//! Everything about a CV that needs neither a browser nor the Typst compiler.

pub mod markup;
pub mod model;
pub mod project;
pub mod share;
pub mod typst;

pub use model::{Body, Cv, Employer, Entry, LoadError, Role, Section, Skill};
