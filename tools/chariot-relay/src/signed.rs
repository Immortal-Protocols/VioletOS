//! Signed rooms (docs/agent-protocol.md#signed-rooms). A `/v2` room is named
//! after an Ed25519 public key: `hex(SHA-256("chariot room v2" || key)[..16])`.
//! A connection takes a place in it only by signing this relay's challenge,
//! `"chariot join v2" || nonce || room || role`, with that key. The relay keeps
//! no list of keys: the name is the commitment, so any instance can check a
//! join on its own, and knowing a name (from a log) does not open the room.
//! The phone and the Mac derive the key from a secret only they hold, afresh
//! every day, so the name changes every day too.
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};

pub fn unhex<const N: usize>(s: &str) -> Option<[u8; N]> {
    let b = s.as_bytes();
    if b.len() != 2 * N {
        return None;
    }
    let digit = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    let mut out = [0u8; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = digit(b[2 * i])? << 4 | digit(b[2 * i + 1])?;
    }
    Some(out)
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// The room a public key opens.
pub fn room_of(key: &[u8; 32]) -> [u8; 16] {
    let digest = Sha256::new().chain_update(b"chariot room v2").chain_update(key).finalize();
    digest[..16].try_into().unwrap()
}

pub fn join_message(nonce: &[u8; 32], room: &[u8; 16], role: &str) -> Vec<u8> {
    [b"chariot join v2" as &[u8], nonce, room, &role.as_bytes()[..1]].concat()
}

/// A string field of a flat JSON object, as the clients write it (no escapes in hex).
pub fn field<'a>(json: &'a str, name: &str) -> Option<&'a str> {
    let at = json.find(&format!("\"{name}\""))? + name.len() + 2;
    let rest = json[at..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    Some(&rest[..rest.find('"')?])
}

/// Whether `reply` (`{"key": HEX, "sig": HEX}`) signs `nonce` for `role` in `room` with the key the room is named after.
pub fn proof_ok(room: &str, role: &str, nonce: &[u8; 32], reply: &str) -> bool {
    let (Some(room), Some(key), Some(sig)) =
        (unhex::<16>(room), field(reply, "key").and_then(unhex::<32>), field(reply, "sig").and_then(unhex::<64>))
    else {
        return false;
    };
    if room_of(&key) != room {
        return false;
    }
    let Ok(key) = VerifyingKey::from_bytes(&key) else { return false };
    // Strict: no small-order keys and no second form of a signature.
    key.verify_strict(&join_message(nonce, &room, role), &Signature::from_bytes(&sig)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    /// The vectors every client derives: tools/chariot-relay/test_relay.py (seed from the room key and the day).
    const VECTORS: [(&str, &str, &str); 2] = [
        ("4d058df8016a8d7699a87369d0199edfb303649553d54722b131cc0a509fa378", "912e70b8ceb24cd62e2bc121a81ab40bd09bf66f45395c31775e4ac8fd046385", "c4931f1f8f9163ca3c1e314acc015166"),
        ("21bea4dedacbc4955bc017348f6226de9dbafce4f21554d65bc18fa144ee8168", "6935922ae427c5ced1a8582f58cbf82eb5cad6365ef6b6f0ac1e9fa697b7195e", "3d5b335f27038f1136b747146de1b2b3"),
    ];

    fn reply(seed: &[u8; 32], nonce: &[u8; 32], room: &str, role: &str) -> String {
        let k = SigningKey::from_bytes(seed);
        let sig = k.sign(&join_message(nonce, &unhex(room).unwrap(), role));
        format!(r#"{{"key": "{}", "sig":"{}"}}"#, hex(k.verifying_key().as_bytes()), hex(&sig.to_bytes()))
    }

    #[test]
    fn rooms_are_named_as_the_clients_name_them() {
        for (seed, key, room) in VECTORS {
            let k = SigningKey::from_bytes(&unhex(seed).unwrap());
            assert_eq!(hex(k.verifying_key().as_bytes()), key);
            assert_eq!(hex(&room_of(&unhex(key).unwrap())), room);
        }
    }

    #[test]
    fn only_the_named_key_signs_in() {
        let seed = unhex::<32>(VECTORS[0].0).unwrap();
        let (room, nonce) = (VECTORS[0].2, [7u8; 32]);
        let good = reply(&seed, &nonce, room, "phone");
        assert!(proof_ok(room, "phone", &nonce, &good));
        assert!(!proof_ok(room, "mac", &nonce, &good), "the other role");
        assert!(!proof_ok(room, "phone", &[8; 32], &good), "another challenge");
        assert!(!proof_ok(VECTORS[1].2, "phone", &nonce, &good), "another day's room");
        assert!(!proof_ok(room, "phone", &nonce, &reply(&[9; 32], &nonce, room, "phone")), "a key the room is not named after");
        let at = good.find("\"sig\":\"").unwrap() + 7;
        let flipped = if &good[at..at + 1] == "0" { "1" } else { "0" };
        let tampered = format!("{}{flipped}{}", &good[..at], &good[at + 1..]);
        assert!(!proof_ok(room, "phone", &nonce, &tampered));
        assert!(!proof_ok(room, "phone", &nonce, "{}") && !proof_ok("nope", "phone", &nonce, &good));
    }

    #[test]
    fn fields() {
        assert_eq!(field(r#"{"a":"1","key" : "ab"}"#, "key"), Some("ab"));
        assert_eq!(field(r#"{"key":1}"#, "key"), None);
        assert_eq!(unhex::<2>("0aff"), Some([10, 255]));
        assert_eq!(unhex::<2>("0AFF"), None);
    }
}
