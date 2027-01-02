//! The Pi engine. This is the only package that knows Pi's command line and record shapes.

mod auth;
mod engine;
mod error;
mod framing;
mod gateway;
mod install;
mod launch;
mod session;
mod translate;

pub use auth::PiProviderAdministration;
pub use engine::PiEngine;
pub use error::PiError;
pub use framing::{Record, RecordReader};
pub use install::{
    check_node, default_install_command, default_node_command, portable_entry, verify_install,
    PiPortableEngine, PORTABLE_ENGINE_VERSION,
};
pub use launch::{build_command, LaunchCommand, SessionSpec};
pub use session::{EventKind, PiSession, SessionEvent};
pub use translate::Translator;
