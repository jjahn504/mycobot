use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("serial port: {0}")]
    Serial(#[from] serialport::Error),

    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),

    #[error("timeout waiting for robot response")]
    Timeout,

    #[error("invalid or unexpected response from robot")]
    InvalidResponse,

    #[error("joint index out of range (expected 1–6, got {0})")]
    InvalidJoint(u8),
}

pub type Result<T> = std::result::Result<T, Error>;
