//! The Pi engine. This is the only package that knows Pi's command line and record shapes.

mod engine;
mod error;
mod framing;
mod launch;
mod session;
mod translate;

pub use engine::PiEngine;
pub use error::PiError;
pub use framing::{Record, RecordReader};
pub use launch::{build_command, LaunchCommand, SessionSpec};
pub use session::{EventKind, PiSession, SessionEvent};
pub use translate::Translator;
