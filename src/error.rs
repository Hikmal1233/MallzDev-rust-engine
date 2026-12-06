use thiserror::Error;

pub type EngineResult<T = ()> = Result<T, EngineError>;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("WhatsApp client error: {0}")]
    Client(String),

    #[error("Media error: {0}")]
    Media(String),

    #[error("Group error: {0}")]
    Group(String),

    #[error("Storage error: {0}")]
    Storage(String),

    #[error("Config error: {0}")]
    Config(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("{0}")]
    Custom(String),
}

impl EngineError {
    pub fn custom(msg: impl Into<String>) -> Self {
        Self::Custom(msg.into())
    }
}

impl From<Box<dyn std::error::Error + Send + Sync>> for EngineError {
    fn from(err: Box<dyn std::error::Error + Send + Sync>) -> Self {
        Self::Custom(err.to_string())
    }
}

impl From<String> for EngineError {
    fn from(s: String) -> Self {
        Self::Custom(s)
    }
}

impl From<&str> for EngineError {
    fn from(s: &str) -> Self {
        Self::Custom(s.to_string())
    }
}
