#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PiError {
    #[error("invalid session spec: {0}")]
    InvalidSpec(String),
    #[error("could not start Pi: {0}")]
    StartFailed(String),
    #[error("Pi rejected the command: {0}")]
    CommandRejected(String),
    #[error("no response from Pi in time")]
    Timeout,
    #[error("the Pi session has ended")]
    SessionEnded,
    #[error("i/o error: {0}")]
    Io(String),
}
