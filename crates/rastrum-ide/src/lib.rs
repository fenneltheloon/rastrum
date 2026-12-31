//! Editor intelligence for Rastrum, independent of any editor protocol.
//!
//! Everything here works on the text of a file and byte offsets into it, so
//! it works on files with errors, while they are being typed. The language
//! server (`rastrum lsp`) turns the results into LSP messages; other hosts
//! (a web playground, tests) can use them directly.
//!
//! - [`syntax`]: a forgiving scanner that finds commands, their arguments and
//!   bracketed bodies, comments and strings. Outline, folding and the
//!   completion context come from it.
//! - [`mod@complete`]: completions and snippets: commands, their arguments and
//!   values, style settings, instruments, part labels, dynamics, variables
//!   and whole-score templates.
//! - [`list`]: the completions that fit what is typed, best first, and the
//!   places to fill in of the one chosen, for editors that draw the list
//!   themselves.
//! - [`mod@hover`]: documentation of commands, settings, elements and
//!   instruments, and what a note is (pitch, duration, bar and beat).
//! - [`hints`]: inlay hints from the compiler's analysis: bar numbers,
//!   pitches with octaves, durations carried over from the note before.
//! - [`nav`]: go to definition (variables, part labels) and links to
//!   included files.
//! - [`templates`]: starting points for new scores.
//! - [`ensemble`]: the players of a new score, and the shorthand for them.
//! - [`project`]: the files of a new score.

pub mod complete;
pub mod ensemble;
pub mod hints;
pub mod hover;
pub mod list;
pub mod nav;
pub mod project;
pub mod syntax;
pub mod templates;

pub use complete::{complete, Completion, CompletionKind};
pub use hints::{inlay_hints, Hint, HintConfig, HintKind};
pub use hover::hover;
pub use syntax::{outline, Node};
