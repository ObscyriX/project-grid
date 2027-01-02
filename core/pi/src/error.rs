#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PiError {
    #[error("invalid session spec: {0}")]
    InvalidSpec(String),
    #[error("could not start the engine: {0}")]
    StartFailed(String),
    #[error("The engine rejected the command: {0}")]
    CommandRejected(String),
    #[error("no response from the engine in time")]
    Timeout,
    #[error("the engine session has ended")]
    SessionEnded,
    #[error("i/o error: {0}")]
    Io(String),
}
