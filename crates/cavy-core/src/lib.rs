//! Everything about a CV that needs neither a browser nor the Typst compiler.

pub mod copy;
pub mod docx;
pub mod hints;
pub mod json_resume;
pub mod letter;
pub mod library;
pub mod links;
pub mod look;
pub mod markup;
pub mod model;
pub mod places;
pub mod project;
pub mod prose;
pub mod share;
#[cfg(feature = "spell")]
pub mod spell;
pub mod typst;

pub use letter::Letter;
pub use library::{Backup, Content, Document};
pub use look::Look;
pub use model::{Body, Cv, Details, Doc, Employer, Entry, LoadError, Role, Section, Skill};
