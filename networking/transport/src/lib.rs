//! QUIC transport for Studworks LAN play.

use std::fs;
use std::net::SocketAddr;
use std::sync::Arc;

use quinn::{ClientConfig, Endpoint, RecvStream, SendStream, ServerConfig};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use studworks_net_proto::{encode, try_decode, ClientMessage, ServerMessage, WireEnvelope};
use thiserror::Error;

pub use quinn::Connection;

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("quinn connect: {0}")]
    Connect(#[from] quinn::ConnectError),
    #[error("quinn connection: {0}")]
    Connection(#[from] quinn::ConnectionError),
    #[error("quinn write: {0}")]
    Write(#[from] quinn::WriteError),
    #[error("quinn read: {0}")]
    Read(String),
    #[error("codec: {0}")]
    Codec(String),
    #[error("tls: {0}")]
    Tls(String),
}

fn required_path(name: &str) -> Result<std::path::PathBuf, TransportError> {
    std::env::var_os(name)
        .map(std::path::PathBuf::from)
        .ok_or_else(|| {
            TransportError::Tls(format!("required environment variable {name} is not set"))
        })
}

fn server_crypto() -> Result<(Vec<CertificateDer<'static>>, PrivateKeyDer<'static>), TransportError>
{
    let cert_path = required_path("STUDWORKS_TLS_CERT_DER")?;
    let key_path = required_path("STUDWORKS_TLS_KEY_DER")?;
    let cert = CertificateDer::from(fs::read(cert_path)?);
    let key = PrivateKeyDer::try_from(fs::read(key_path)?)
        .map_err(|e| TransportError::Tls(e.to_string()))?;
    Ok((vec![cert], key))
}

pub fn listen(addr: SocketAddr) -> Result<Endpoint, TransportError> {
    let (certs, key) = server_crypto()?;
    let mut server = ServerConfig::with_single_cert(certs, key)
        .map_err(|e| TransportError::Tls(e.to_string()))?;
    let transport = Arc::get_mut(&mut server.transport).expect("transport unique");
    transport.max_concurrent_bidi_streams(32u32.into());
    Endpoint::server(server, addr).map_err(TransportError::Io)
}

fn verified_client_config() -> Result<ClientConfig, TransportError> {
    let cert_path = required_path("STUDWORKS_TLS_SERVER_CERT_DER")?;
    let trusted_cert = CertificateDer::from(fs::read(cert_path)?);
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(trusted_cert)
        .map_err(|e| TransportError::Tls(e.to_string()))?;
    let provider = rustls::crypto::CryptoProvider::get_default()
        .cloned()
        .ok_or_else(|| TransportError::Tls("no default Rustls crypto provider installed".into()))?;
    let crypto = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| TransportError::Tls(e.to_string()))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(ClientConfig::new(Arc::new(
        quinn::crypto::rustls::QuicClientConfig::try_from(crypto)
            .map_err(|e| TransportError::Tls(e.to_string()))?,
    )))
}

pub async fn connect(
    server_addr: SocketAddr,
) -> Result<(Connection, SendStream, RecvStream), TransportError> {
    let mut endpoint = Endpoint::client("0.0.0.0:0".parse().expect("valid ephemeral bind"))?;
    endpoint.set_default_client_config(verified_client_config()?);
    let server_name =
        std::env::var("STUDWORKS_TLS_SERVER_NAME").unwrap_or_else(|_| "localhost".to_string());
    let connection = endpoint.connect(server_addr, &server_name)?.await?;
    let (send, recv) = connection.open_bi().await?;
    Ok((connection, send, recv))
}

pub async fn send_client(send: &mut SendStream, msg: ClientMessage) -> Result<(), TransportError> {
    let bytes =
        encode(&WireEnvelope::Client(msg)).map_err(|e| TransportError::Codec(e.to_string()))?;
    send.write_all(&bytes).await?;
    Ok(())
}

pub async fn send_server(send: &mut SendStream, msg: ServerMessage) -> Result<(), TransportError> {
    let bytes =
        encode(&WireEnvelope::Server(msg)).map_err(|e| TransportError::Codec(e.to_string()))?;
    send.write_all(&bytes).await?;
    Ok(())
}

pub struct FrameReader {
    buf: Vec<u8>,
}

impl Default for FrameReader {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameReader {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(4096),
        }
    }

    pub async fn next_envelope(
        &mut self,
        recv: &mut RecvStream,
    ) -> Result<Option<WireEnvelope>, TransportError> {
        loop {
            match try_decode(&mut self.buf).map_err(|e| TransportError::Codec(e.to_string()))? {
                Some(msg) => return Ok(Some(msg)),
                None => {
                    let mut chunk = [0u8; 2048];
                    match recv.read(&mut chunk).await {
                        Ok(Some(n)) => self.buf.extend_from_slice(&chunk[..n]),
                        Ok(None) => return Ok(None),
                        Err(e) => return Err(TransportError::Read(e.to_string())),
                    }
                }
            }
        }
    }
}
