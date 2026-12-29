//! Checks what a browser says about a passkey, after Web Authentication
//! (<https://www.w3.org/TR/webauthn-3/>). Only ES256 is taken, which every
//! device offers, and no statement about the maker of the device is asked.

use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use p256::pkcs8::DecodePublicKey;
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// The flags for a person who was there and was recognized.
const PRESENT: u8 = 1;
const VERIFIED: u8 = 4;

#[derive(Clone, Copy, PartialEq)]
pub enum Act {
    Create,
    Get,
}

/// What the answer has to be about.
pub struct Expected<'a> {
    pub act: Act,
    pub challenge: &'a [u8],
    /// The address of the page, and its host alone.
    pub origin: &'a str,
    pub host: &'a str,
}

pub struct Answer {
    pub client_data: Vec<u8>,
    pub authenticator_data: Vec<u8>,
}

impl Answer {
    /// The counter of the passkey, if the answer fits.
    pub fn check(&self, expected: &Expected) -> Option<u32> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct ClientData {
            r#type: String,
            challenge: String,
            origin: String,
            #[serde(default)]
            cross_origin: bool,
        }
        let client: ClientData = serde_json::from_slice(&self.client_data).ok()?;
        let act = match expected.act {
            Act::Create => "webauthn.create",
            Act::Get => "webauthn.get",
        };
        let data = &self.authenticator_data;
        let host = Sha256::digest(expected.host.as_bytes());
        let flags = *data.get(32)?;
        let fits = client.r#type == act
            && client.challenge == base64url(expected.challenge)
            && client.origin == expected.origin
            && !client.cross_origin
            && data[..32] == host[..]
            && flags & PRESENT != 0
            && flags & VERIFIED != 0;
        let counter = data.get(33..37)?.try_into().ok()?;
        fits.then_some(u32::from_be_bytes(counter))
    }

    /// Whether the owner of the key gave this answer.
    pub fn signed(&self, key: &[u8], signature: &[u8]) -> bool {
        let Ok(key) = VerifyingKey::from_public_key_der(key) else {
            return false;
        };
        let mut signed = self.authenticator_data.clone();
        signed.extend(Sha256::digest(&self.client_data));
        let signature = Signature::from_der(signature);
        signature.is_ok_and(|signature| key.verify(&signed, &signature).is_ok())
    }
}

/// Whether it is a public key that can be checked against later.
pub fn is_key(key: &[u8]) -> bool {
    VerifyingKey::from_public_key_der(key).is_ok()
}

/// A counter that does not grow comes from a copy of the passkey. Passkeys
/// that are shared between devices have none and always say zero.
pub fn advances(before: u32, now: u32) -> bool {
    now > before || (now == 0 && before == 0)
}

pub fn base64url(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let mut word = 0;
        for at in 0..3 {
            word = word << 8 | u32::from(three.get(at).copied().unwrap_or(0));
        }
        for at in 0..=three.len() {
            let six = word >> (18 - 6 * at) & 63;
            out.push(char::from(LETTERS[six as usize]));
        }
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use p256::ecdsa::SigningKey;
    use p256::ecdsa::signature::Signer;
    use p256::pkcs8::EncodePublicKey;
    use serde_json::json;

    /// A device with one passkey.
    pub struct Device(SigningKey);

    impl Device {
        pub fn new() -> Self {
            Self(SigningKey::from_slice(&[7; 32]).unwrap())
        }

        pub fn another() -> Self {
            Self(SigningKey::from_slice(&[8; 32]).unwrap())
        }

        pub fn key(&self) -> Vec<u8> {
            let key = self.0.verifying_key().to_public_key_der().unwrap();
            key.as_bytes().to_vec()
        }

        pub fn answer(&self, expected: &Expected, flags: u8) -> (Answer, Vec<u8>) {
            let act = match expected.act {
                Act::Create => "webauthn.create",
                Act::Get => "webauthn.get",
            };
            let client = json!({
                "type": act, "challenge": base64url(expected.challenge),
                "origin": expected.origin, "crossOrigin": false,
            });
            let mut data = Sha256::digest(expected.host.as_bytes()).to_vec();
            data.extend([flags, 0, 0, 0, 9]);
            let answer = Answer {
                client_data: client.to_string().into_bytes(),
                authenticator_data: data,
            };
            let mut signed = answer.authenticator_data.clone();
            signed.extend(Sha256::digest(&answer.client_data));
            let signature: Signature = self.0.sign(&signed);
            (answer, signature.to_der().as_bytes().to_vec())
        }
    }

    const EXPECTED: Expected = Expected {
        act: Act::Get,
        challenge: b"challenge",
        origin: "https://desk.example",
        host: "desk.example",
    };

    #[test]
    fn the_answer_of_the_device_is_taken() {
        let device = Device::new();
        let (answer, signature) = device.answer(&EXPECTED, PRESENT | VERIFIED);
        assert_eq!(answer.check(&EXPECTED), Some(9));
        assert!(is_key(&device.key()) && answer.signed(&device.key(), &signature));
    }

    #[test]
    fn an_answer_to_something_else_is_refused() {
        let device = Device::new();
        for other in [
            Expected {
                act: Act::Create,
                ..EXPECTED
            },
            Expected {
                challenge: b"another",
                ..EXPECTED
            },
            Expected {
                origin: "https://other.example",
                ..EXPECTED
            },
            Expected {
                host: "other.example",
                ..EXPECTED
            },
        ] {
            let (answer, _) = device.answer(&other, PRESENT | VERIFIED);
            assert_eq!(answer.check(&EXPECTED), None);
        }
        for flags in [0, PRESENT, VERIFIED] {
            let (answer, _) = device.answer(&EXPECTED, flags);
            assert_eq!(answer.check(&EXPECTED), None, "{flags}");
        }
    }

    #[test]
    fn a_changed_answer_or_another_key_is_refused() {
        let device = Device::new();
        let (mut answer, signature) = device.answer(&EXPECTED, PRESENT | VERIFIED);
        let other = Device::another();
        assert!(!answer.signed(&other.key(), &signature));
        assert!(!answer.signed(b"", &signature) && !answer.signed(&device.key(), b""));
        answer.authenticator_data[36] = 10;
        assert!(!answer.signed(&device.key(), &signature));
    }

    #[test]
    fn a_counter_never_goes_back() {
        assert!(advances(0, 0) && advances(0, 1) && advances(1, 2));
        assert!(!advances(1, 1) && !advances(2, 1) && !advances(1, 0));
    }

    #[test]
    fn bytes_are_written_as_the_browser_writes_them() {
        for (bytes, text) in [
            (&b""[..], ""),
            (b"f", "Zg"),
            (b"fo", "Zm8"),
            (b"foo", "Zm9v"),
            (b"\xfb\xff", "-_8"),
        ] {
            assert_eq!(base64url(bytes), text);
        }
    }
}
