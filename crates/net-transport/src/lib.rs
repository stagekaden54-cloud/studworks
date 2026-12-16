//! QUIC transport for Studworks LAN play.

use std::net::SocketAddr;
use std::sync::Arc;

use quinn::{ClientConfig, Endpoint, RecvStream, SendStream, ServerConfig};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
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

fn server_crypto() -> Result<(Vec<CertificateDer<'static>>, PrivateKeyDer<'static>), TransportError>
{
    let cert = rcgen::generate_simple_self_signed(["localhost".into(), "127.0.0.1".into()])
        .map_err(|e| TransportError::Tls(e.to_string()))?;
    let cert_der = CertificateDer::from(cert.cert);
    let key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()));
    Ok((vec![cert_der], key_der))
}

pub fn listen(addr: SocketAddr) -> Result<Endpoint, TransportError> {
    let (certs, key) = server_crypto()?;
    let mut server = ServerConfig::with_single_cert(certs, key)
        .map_err(|e| TransportError::Tls(e.to_string()))?;
    let transport = Arc::get_mut(&mut server.transport).expect("transport unique");
    transport.max_concurrent_bidi_streams(32u32.into());
    Endpoint::server(server, addr).map_err(TransportError::Io)
}

fn insecure_client_config() -> Result<ClientConfig, TransportError> {
    #[derive(Debug)]
    struct SkipServerVerification;

    impl rustls::client::danger::ServerCertVerifier for SkipServerVerification {
        fn verify_server_cert(
            &self,
            _end_entity: &CertificateDer<'_>,
            _intermediates: &[CertificateDer<'_>],
            _server_name: &rustls::pki_types::ServerName<'_>,
            _ocsp_response: &[u8],
            _now: rustls::pki_types::UnixTime,
        ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
            Ok(rustls::client::danger::ServerCertVerified::assertion())
        }

        fn verify_tls12_signature(
            &self,
            _message: &[u8],
            _cert: &CertificateDer<'_>,
            _dss: &rustls::DigitallySignedStruct,
        ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
            Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
        }

        fn verify_tls13_signature(
            &self,
            _message: &[u8],
            _cert: &CertificateDer<'_>,
            _dss: &rustls::DigitallySignedStruct,
        ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
            Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
        }

        fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
            #[allow(deprecated)]
            {
                rustls::crypto::ring::default_provider()
                    .signature_verification_algorithms
                    .supported_schemes()
            }
        }
    }

    #[allow(deprecated)]
    let crypto = rustls::ClientConfig::builder()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(SkipServerVerification))
        .with_no_client_auth();
    Ok(ClientConfig::new(Arc::new(
        quinn::crypto::rustls::QuicClientConfig::try_from(crypto)
            .map_err(|e| TransportError::Tls(e.to_string()))?,
    )))
}

pub async fn connect(
    server_addr: SocketAddr,
) -> Result<(Connection, SendStream, RecvStream), TransportError> {
    let mut endpoint = Endpoint::client("0.0.0.0:0".parse().unwrap())?;
    endpoint.set_default_client_config(insecure_client_config()?);
    let connection = endpoint.connect(server_addr, "localhost")?.await?;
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
