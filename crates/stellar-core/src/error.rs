use stellar_cdp::CdpError;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("not connected to Steam")]
    NotConnected,
    #[error("no attached page with id {0}")]
    NoSuchPage(String),
    #[error("page script threw: {0}")]
    Script(String),
    #[error(transparent)]
    Cdp(#[from] CdpError),
    #[error("supervisor has stopped")]
    Stopped,
}
