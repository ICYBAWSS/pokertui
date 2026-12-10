//! Human-friendly room codes.
//!
//! A room is five random decimal digits, e.g. `48213`. The code is the
//! capability. Topic names and the key that encrypts every packet are *hashed
//! from* the code, so someone who lists the public broker's topics sees opaque
//! ids and cannot read or spoof a table without the code.
//!
//! Only 100,000 codes exist, so someone willing to try all of them can find a
//! table. That is the price of a code you can read out over the phone.

use crate::crypto::random_bytes;
use anyhow::{Result, bail};
use hkdf::Hkdf;
use sha2::{Digest, Sha256};

pub const CODE_LEN: usize = 5;
/// How many codes exist: 00000 to 99999.
const CODE_SPACE: u32 = 100_000;

/// The code as a number, big-endian in 8 bytes.
pub type RoomId = [u8; 8];

pub fn generate() -> Result<(RoomId, String)> {
    // Rejection sampling keeps every code equally likely (no modulo bias).
    let limit = u32::MAX - u32::MAX % CODE_SPACE;
    let n = loop {
        let v = u32::from_be_bytes(random_bytes::<4>()?);
        if v < limit {
            break v % CODE_SPACE;
        }
    };
    let id = (n as u64).to_be_bytes();
    Ok((id, encode(&id)))
}

pub fn encode(id: &RoomId) -> String {
    format!("{:0width$}", u64::from_be_bytes(*id) % CODE_SPACE as u64, width = CODE_LEN)
}

pub fn decode(code: &str) -> Result<RoomId> {
    let cleaned: String = code.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
    if let Some(bad) = cleaned.chars().find(|c| !c.is_ascii_digit()) {
        bail!("`{bad}` is not a digit: room codes are {CODE_LEN} digits");
    }
    if cleaned.len() != CODE_LEN {
        bail!("room code must have {CODE_LEN} digits, got {}", cleaned.len());
    }
    let n: u64 = cleaned.parse()?;
    Ok(n.to_be_bytes())
}

/// Opaque topic id: the broker (and anyone listing topics) never sees the code.
pub fn topic_id(id: &RoomId) -> String {
    let mut h = Sha256::new();
    h.update(b"pokertui-topic-v3");
    h.update(id);
    h.finalize()[..12].iter().map(|b| format!("{b:02x}")).collect()
}

/// Key that encrypts every packet in the room.
pub fn room_key(id: &RoomId) -> [u8; 32] {
    let mut okm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(b"pokertui-room-v3"), id)
        .expand(b"packet-key", &mut okm)
        .expect("32-byte hkdf output");
    okm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for _ in 0..256 {
            let (id, code) = generate().unwrap();
            assert_eq!(code.len(), CODE_LEN);
            assert!(code.chars().all(|c| c.is_ascii_digit()));
            assert_eq!(decode(&code).unwrap(), id);
        }
    }

    #[test]
    fn keeps_leading_zeros() {
        let id = decode("00042").unwrap();
        assert_eq!(encode(&id), "00042");
        assert_eq!(decode("0 0-04 2").unwrap(), id, "spaces and dashes are ignored");
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode("nope").is_err());
        assert!(decode("12a45").is_err());
        assert!(decode("1234").is_err(), "too short");
        assert!(decode("123456").is_err(), "too long");
        assert!(decode("K7Q2-9XZP-4M8T").is_err(), "old 12-character codes are gone");
        assert!(decode("00000").is_ok());
        assert!(decode("99999").is_ok());
    }

    #[test]
    fn topic_and_key_do_not_reveal_the_code() {
        let a = decode("12345").unwrap();
        let b = decode("12346").unwrap();
        assert_ne!(topic_id(&a), topic_id(&b));
        assert_ne!(room_key(&a), room_key(&b));
        assert!(!topic_id(&a).contains("12345"));
    }
}
