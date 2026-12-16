//! Length-prefixed bincode frames for session messages over a byte stream.

use serde::{Deserialize, Serialize};

use crate::{ClientMessage, ServerMessage};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum WireEnvelope {
    Client(ClientMessage),
    Server(ServerMessage),
}

#[derive(Debug)]
pub enum CodecError {
    Bincode(bincode::Error),
    FrameTooLarge(usize),
    Truncated,
}

impl std::fmt::Display for CodecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CodecError::Bincode(e) => write!(f, "bincode: {e}"),
            CodecError::FrameTooLarge(n) => write!(f, "frame too large: {n} bytes"),
            CodecError::Truncated => write!(f, "truncated frame"),
        }
    }
}

impl std::error::Error for CodecError {}

const MAX_FRAME: usize = 1024 * 1024;

pub fn encode(msg: &WireEnvelope) -> Result<Vec<u8>, CodecError> {
    let payload = bincode::serialize(msg).map_err(CodecError::Bincode)?;
    if payload.len() > MAX_FRAME {
        return Err(CodecError::FrameTooLarge(payload.len()));
    }
    let mut out = Vec::with_capacity(4 + payload.len());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

pub fn try_decode(buf: &mut Vec<u8>) -> Result<Option<WireEnvelope>, CodecError> {
    if buf.len() < 4 {
        return Ok(None);
    }
    let len = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
    if len > MAX_FRAME {
        return Err(CodecError::FrameTooLarge(len));
    }
    if buf.len() < 4 + len {
        return Ok(None);
    }
    let payload = &buf[4..4 + len];
    let msg = bincode::deserialize(payload).map_err(CodecError::Bincode)?;
    buf.drain(..4 + len);
    Ok(Some(msg))
}

#[cfg(test)]
mod tests {
    use super::*;
    use studworks_player_system::PlayerId;

    #[test]
    fn roundtrip_client_join() {
        let id = PlayerId::new(7).unwrap();
        let env = WireEnvelope::Client(ClientMessage::Join {
            player_id: id,
            username: "Tester".into(),
        });
        let bytes = encode(&env).unwrap();
        let mut buf = bytes;
        let decoded = try_decode(&mut buf).unwrap().unwrap();
        assert_eq!(decoded, env);
        assert!(buf.is_empty());
    }
}
