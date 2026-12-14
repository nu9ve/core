//! Brand DNA of the suite (contracts/nu9ve-brand-v1.md): colors with roles and modes, typography, logos with
//! variants and rules, defined once and reused by reference. A DNA has a scope (brand, collection, design),
//! extends another (`extends`) and works with other brands (`with`); [`layers::resolve`] turns a library into
//! the one effective DNA an app checks designs against.
//!
//! It is not the identity of a suite app (that is nu9ve-theme-v1 §7) and not a profile (nu9ve-profile-v1).
//! First user: jiu. Cases shared with any other implementation: data/brand-examples-v1.json.

pub mod color;
pub mod dna;
pub mod issue;
pub mod layers;

pub use dna::{Dna, FORMAT};
pub use issue::{Issue, Severity};
pub use layers::{Resolved, resolve};
