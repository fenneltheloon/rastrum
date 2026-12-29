//! What the Rastrum installer does, without its interface: find what is on
//! this computer, make a plan from a set of choices, and carry it out.
//!
//! It installs from a checkout (`install.sh`), downloading the finished
//! programs from the latest release or compiling them with cargo, or from
//! the files that come with the desktop editor ([`env::Env::bundled`]),
//! where everything is built already.

pub mod editors;
pub mod env;
pub mod exec;
pub mod fonts;
pub mod plan;
pub mod release;
