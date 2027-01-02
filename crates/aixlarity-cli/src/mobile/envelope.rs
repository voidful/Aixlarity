//! Phone and desktop exchange the key as part of the code the owner
//! transfers in person. The relay only sees a random pairing code and
//! a key identifier. It cannot turn a request into a different message,
//! move it to another project link or extend its lifetime.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use ring::{
    aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_128_GCM},
    digest::{digest, SHA256},
};
use serde::{Deserialize, Serialize};

use super::Outcome;

pub(super) struct Key {
    inner: LessSafeKey,
    pub tag: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Envelope {
    pub nonce: String,
    #[serde(rename = "box")]
    ciphertext: String,
    pub sequence: u64,
    pub expires_at: u64,
}

#[derive(Serialize)]
pub(super) struct Receipt {
    pub nonce: String,
    pub result: Outcome,
}

impl Key {
    pub fn parse(value: &str) -> Option<Self> {
        if value.len() != 22 {
            return None;
        }
        let mut secret = B64.decode(value).ok()?;
        let key = UnboundKey::new(&AES_128_GCM, &secret);
        let tag = B64.encode(&digest(&SHA256, &secret).as_ref()[..16]);
        secret.fill(0);
        std::hint::black_box(secret);
        Some(Self {
            inner: LessSafeKey::new(key.ok()?),
            tag,
        })
    }

    pub fn open(
        &self,
        envelope: &Envelope,
        device: &str,
        sequence: u64,
        now: u64,
    ) -> Result<(String, bool), Outcome> {
        let expires = envelope.expires_at;
        if sequence != envelope.sequence || expires <= now || expires > now.saturating_add(35) {
            return Err(Outcome::Stale);
        }
        if envelope.nonce.len() != 16 || !(23..=5483).contains(&envelope.ciphertext.len()) {
            return Err(Outcome::Denied);
        }
        let nonce = B64.decode(&envelope.nonce).map_err(|_| Outcome::Denied)?;
        let nonce = Nonce::try_assume_unique_for_key(&nonce).map_err(|_| Outcome::Denied)?;
        let mut sealed = B64
            .decode(&envelope.ciphertext)
            .map_err(|_| Outcome::Denied)?;
        let header = format!("aixlarity:goal:v1\n{device}\n{sequence}\n{expires}");
        let plain = self
            .inner
            .open_in_place(nonce, Aad::from(header.as_bytes()), &mut sealed)
            .map_err(|_| Outcome::Denied)?;
        let Some((&review, body)) = plain.split_first() else {
            return Err(Outcome::Denied);
        };
        let text = std::str::from_utf8(body)
            .map_err(|_| Outcome::Denied)?
            .trim();
        if review > 1 || text.is_empty() || body.len() > 4095 || text.contains('\0') {
            return Err(Outcome::Denied);
        }
        let result = (text.to_owned(), review == 1);
        sealed.fill(0);
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Same published test bytes as the Dart test. The little padlock in
    // the UI must correspond to an actual cross-language exchange.
    const ID: &str = "039166e9-a052-4ce0-84fe-450af9fcfa19";
    fn sample() -> Envelope {
        Envelope {
            nonce: "EBESExQVFhcYGRob".into(),
            ciphertext: "xcagM-v3PAmvcbVcYS0boZ0Wb1aOa6l5n4dMK5vOfb_f0A".into(),
            sequence: 9,
            expires_at: 2_000_000_030,
        }
    }
    #[test]
    fn dart_mobile_request_only_opens_once_it_matches_this_desktop() {
        let key = Key::parse("AAECAwQFBgcICQoLDA0ODw").unwrap();
        assert_eq!(key.tag, "vkXLJgW_Nr695oSEGijw_Q");
        let mut payload = sample();
        let now = 2_000_000_000;
        assert_eq!(
            key.open(&payload, ID, 9, now),
            Ok(("補上測試\n🧪".into(), true))
        );
        assert_eq!(key.open(&payload, "another", 9, now), Err(Outcome::Denied));
        assert_eq!(key.open(&payload, ID, 8, now), Err(Outcome::Stale));
        assert_eq!(key.open(&payload, ID, 9, now + 30), Err(Outcome::Stale));
        assert_eq!(key.open(&payload, ID, 9, now - 6), Err(Outcome::Stale));
        payload.expires_at += 1;
        assert_eq!(key.open(&payload, ID, 9, now), Err(Outcome::Denied));
        payload = sample();
        payload.ciphertext.replace_range(..1, "d");
        assert_eq!(key.open(&payload, ID, 9, now), Err(Outcome::Denied));
        for bad in [
            "",
            "not a code",
            "AAECAwQFBgcICQoLDA0ODw==",
            "AAECAwQFBgcICQoLDA0OD!",
        ] {
            assert!(Key::parse(bad).is_none());
        }
    }
}
