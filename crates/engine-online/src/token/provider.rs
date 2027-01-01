//! Verification of third-party identity tokens (compact JWTs) exchanged for engine tokens.
//!
//! Keys are configured statically by the operator: nothing is fetched and no network is used.
//! Two provider kinds exist. A `custom` provider is the studio's own account backend and signs
//! with HMAC-SHA-256 (`HS256`, a shared secret) or Ed25519 (`EdDSA`). An `openid` provider
//! signs ID tokens with `RS256`, `ES256` or `EdDSA`; shared secrets are refused for it. The
//! algorithm comes from the configured key, never from the token alone.
use crate::text::valid_ident;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{hmac, signature};
use serde::Deserialize;
use std::fmt;
use zeroize::Zeroizing;

/// Longest provider token accepted.
pub const MAX_PROVIDER_TOKEN_BYTES: usize = 8 * 1024;
/// Longest provider name (it prefixes the subjects of its players).
pub const MAX_PROVIDER_NAME_BYTES: usize = 24;
const MAX_PROVIDER_SUBJECT_BYTES: usize = 255;
const CLOCK_SKEW_SECS: u64 = 60;
const MIN_SHARED_SECRET_BYTES: usize = 32;

/// Which kind of issuer a provider is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    /// The studio's own account backend.
    Custom,
    /// An OpenID Connect issuer.
    Openid,
}

/// One verification key of a provider.
pub enum ProviderKey {
    /// Shared secret of `HS256` (custom providers only).
    Hs256(Zeroizing<Vec<u8>>),
    /// RSA public key of `RS256`: modulus and exponent, big endian.
    Rs256 {
        /// Modulus.
        n: Vec<u8>,
        /// Public exponent.
        e: Vec<u8>,
    },
    /// Uncompressed P-256 public point of `ES256` (65 bytes).
    Es256(Vec<u8>),
    /// Ed25519 public key of `EdDSA`.
    EdDsa(Vec<u8>),
}
impl ProviderKey {
    fn algorithm(&self) -> &'static str {
        match self {
            Self::Hs256(_) => "HS256",
            Self::Rs256 { .. } => "RS256",
            Self::Es256(_) => "ES256",
            Self::EdDsa(_) => "EdDSA",
        }
    }
    fn verifies(&self, message: &[u8], tag: &[u8]) -> bool {
        match self {
            Self::Hs256(secret) => {
                let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
                hmac::verify(&key, message, tag).is_ok()
            }
            Self::Rs256 { n, e } => signature::RsaPublicKeyComponents { n, e }
                .verify(&signature::RSA_PKCS1_2048_8192_SHA256, message, tag)
                .is_ok(),
            Self::Es256(point) => {
                signature::UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_FIXED, point)
                    .verify(message, tag)
                    .is_ok()
            }
            Self::EdDsa(public) => signature::UnparsedPublicKey::new(&signature::ED25519, public)
                .verify(message, tag)
                .is_ok(),
        }
    }
}
impl fmt::Debug for ProviderKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ProviderKey({})", self.algorithm())
    }
}

/// Why a provider token was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProviderError {
    /// Not a compact JWT with the required claims.
    Malformed,
    /// No configured key has the token's algorithm and key id.
    UnknownKey,
    /// The signature does not verify.
    BadSignature,
    /// Another issuer.
    WrongIssuer,
    /// Another audience.
    WrongAudience,
    /// Past its expiry.
    Expired,
    /// Not valid yet.
    NotYetValid,
}

#[derive(Deserialize)]
struct Header {
    alg: String,
    #[serde(default)]
    kid: Option<String>,
    #[serde(default)]
    crit: Option<serde_json::Value>,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Audience {
    One(String),
    Many(Vec<String>),
}
#[derive(Deserialize)]
struct Payload {
    iss: String,
    sub: String,
    aud: Audience,
    exp: u64,
    #[serde(default)]
    nbf: Option<u64>,
    #[serde(default)]
    azp: Option<String>,
}

/// A configured identity provider.
#[derive(Debug)]
pub struct Provider {
    name: String,
    issuer: String,
    audience: String,
    keys: Vec<(Option<String>, ProviderKey)>,
}
impl Provider {
    /// A provider called `name` that accepts tokens of `issuer` for `audience`, signed by one of
    /// `keys` (each with its optional key id).
    ///
    /// # Errors
    ///
    /// A text naming the refused setting: an unusable name, an empty issuer, audience or key
    /// list, a shared secret for an OpenID provider or an asymmetric RSA or P-256 key for a
    /// custom one, or a key of the wrong size.
    pub fn new(
        name: impl Into<String>,
        kind: ProviderKind,
        issuer: impl Into<String>,
        audience: impl Into<String>,
        keys: Vec<(Option<String>, ProviderKey)>,
    ) -> Result<Self, &'static str> {
        let (name, issuer, audience) = (name.into(), issuer.into(), audience.into());
        if !valid_ident(&name, MAX_PROVIDER_NAME_BYTES) || name == "guest" {
            return Err("provider name");
        }
        if issuer.is_empty() || audience.is_empty() || keys.is_empty() {
            return Err("provider issuer, audience and keys are required");
        }
        for (_, key) in &keys {
            let fits = match key {
                ProviderKey::Hs256(secret) => {
                    kind == ProviderKind::Custom && secret.len() >= MIN_SHARED_SECRET_BYTES
                }
                ProviderKey::Rs256 { n, e } => {
                    kind == ProviderKind::Openid && n.len() >= 256 && !e.is_empty()
                }
                ProviderKey::Es256(point) => kind == ProviderKind::Openid && point.len() == 65,
                ProviderKey::EdDsa(public) => public.len() == 32,
            };
            if !fits {
                return Err("provider key does not fit the provider kind");
            }
        }
        Ok(Self {
            name,
            issuer,
            audience,
            keys,
        })
    }
    /// The provider's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Checks signature, issuer, audience and validity window and returns the token's subject.
    ///
    /// # Errors
    ///
    /// The [`ProviderError`] of the first check that fails.
    pub fn verify(&self, token: &[u8], now_unix: u64) -> Result<String, ProviderError> {
        use ProviderError as E;
        if token.len() > MAX_PROVIDER_TOKEN_BYTES {
            return Err(E::Malformed);
        }
        let text = std::str::from_utf8(token).map_err(|_| E::Malformed)?;
        let (message, tag) = text.rsplit_once('.').ok_or(E::Malformed)?;
        let (header, payload) = message.split_once('.').ok_or(E::Malformed)?;
        let decode = |part: &str| URL_SAFE_NO_PAD.decode(part).map_err(|_| E::Malformed);
        let header: Header = serde_json::from_slice(&decode(header)?).map_err(|_| E::Malformed)?;
        if header.crit.is_some() {
            return Err(E::Malformed);
        }
        let tag = decode(tag)?;
        let mut candidates = self
            .keys
            .iter()
            .filter(|(kid, key)| {
                key.algorithm() == header.alg
                    && (header.kid.is_none() || kid.is_none() || *kid == header.kid)
            })
            .peekable();
        if candidates.peek().is_none() {
            return Err(E::UnknownKey);
        }
        if !candidates.any(|(_, key)| key.verifies(message.as_bytes(), &tag)) {
            return Err(E::BadSignature);
        }
        let claims: Payload =
            serde_json::from_slice(&decode(payload)?).map_err(|_| E::Malformed)?;
        if claims.iss != self.issuer {
            return Err(E::WrongIssuer);
        }
        let audience_ok = match &claims.aud {
            Audience::One(one) => *one == self.audience,
            Audience::Many(many) => {
                many.contains(&self.audience)
                    && (many.len() == 1 || claims.azp.as_ref() == Some(&self.audience))
            }
        };
        if !audience_ok {
            return Err(E::WrongAudience);
        }
        if claims.exp.saturating_add(CLOCK_SKEW_SECS) <= now_unix {
            return Err(E::Expired);
        }
        if claims
            .nbf
            .is_some_and(|nbf| nbf > now_unix.saturating_add(CLOCK_SKEW_SECS))
        {
            return Err(E::NotYetValid);
        }
        if claims.sub.is_empty() || claims.sub.len() > MAX_PROVIDER_SUBJECT_BYTES {
            return Err(E::Malformed);
        }
        Ok(claims.sub)
    }
}

/// Test signers for provider tokens.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use ring::{
        rand::SystemRandom,
        signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
    };

    pub(crate) const SECRET: &[u8] = b"0123456789abcdef0123456789abcdef";

    pub(crate) fn part(json: &str) -> String {
        URL_SAFE_NO_PAD.encode(json)
    }
    pub(crate) fn claims(iss: &str, aud: &str, sub: &str, exp: u64) -> String {
        format!(r#"{{"iss":"{iss}","aud":"{aud}","sub":"{sub}","exp":{exp}}}"#)
    }
    pub(crate) fn hs256(secret: &[u8], claims: &str) -> String {
        let message = format!("{}.{}", part(r#"{"alg":"HS256"}"#), part(claims));
        let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
        let tag = hmac::sign(&key, message.as_bytes());
        format!("{message}.{}", URL_SAFE_NO_PAD.encode(tag))
    }
    /// An OpenID issuer with an ES256 key.
    pub(crate) struct Es256Issuer {
        pair: EcdsaKeyPair,
        rng: SystemRandom,
    }
    impl Es256Issuer {
        pub(crate) fn new() -> Self {
            let rng = SystemRandom::new();
            let der = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
            let pair =
                EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, der.as_ref(), &rng)
                    .unwrap();
            Self { pair, rng }
        }
        pub(crate) fn key(&self) -> (Option<String>, ProviderKey) {
            let point = self.pair.public_key().as_ref().to_vec();
            (Some("e1".into()), ProviderKey::Es256(point))
        }
        pub(crate) fn sign(&self, claims: &str) -> String {
            let message = format!("{}.{}", part(r#"{"alg":"ES256","kid":"e1"}"#), part(claims));
            let tag = self.pair.sign(&self.rng, message.as_bytes()).unwrap();
            format!("{message}.{}", URL_SAFE_NO_PAD.encode(tag))
        }
    }
    pub(crate) fn custom() -> Provider {
        Provider::new(
            "studio",
            ProviderKind::Custom,
            "studio-backend",
            "game",
            vec![(None, ProviderKey::Hs256(Zeroizing::new(SECRET.to_vec())))],
        )
        .unwrap()
    }
    pub(crate) fn openid(issuer: &Es256Issuer) -> Provider {
        Provider::new(
            "oidc",
            ProviderKind::Openid,
            "https://issuer.test",
            "game",
            vec![issuer.key()],
        )
        .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::{testing::*, *};

    const NOW: u64 = 1_800_000_000;
    /// An RS256 token for `rsa-user` (issuer `https://issuer.test`, audience `game`) made with
    /// OpenSSL, and the modulus of its discarded key.
    const RSA_TOKEN: &str = concat!(
        "eyJhbGciOiJSUzI1NiIsImtpZCI6InIxIn0.eyJpc3MiOiJodHRwczovL2lzc3Vlci50ZXN0Iiwic3Vi",
        "IjoicnNhLXVzZXIiLCJhdWQiOiJnYW1lIiwiZXhwIjo0MDAwMDAwMDAwfQ.CiwGQCQyTlAmW2FlIBVWT",
        "pYgMOMcmzJUoOnvD2X6jbbaoMGE9tgZz7m9e90GGzEuHonozBrBNj-9Kvx9YmWwkQsxvDt0J-VwNtGpR",
        "oGtZSRXLUo8w1-0lsPcQa0-HZY9My8YE0qDthwM0RVdBe60LpTzADQ0vdN6LD-DCEaCvf8x7a7X74KDy",
        "DUOlZh1Shz4htKF3YqUbKxCCNco67qqPF3SSzQKpyKDUD-4l8-oasNWCuBAAWr2TYgcC5u6nlL50rgj_",
        "MxqRsLbkv3XcWeI6cHeR0D6aL2GnfNbTY1RbclN5cxpoY26a9Q-IO3Vq5FcjCekpOYYHwvfEQMysaro-",
        "g",
    );
    const RSA_MODULUS: &str = concat!(
        "B068BA07A6C411B20DECEF6ECCD74B4CD3F54F0EA2F9422E2202A921CC13EF66E56442E8EB704637",
        "0B7BDFD8CB6B28ED4E944B4250F4EDD6336109DF9CCB7E38D468D0B97FCE20ECE808D89879E72184",
        "1F84206A3ACCA126D9D52D5564DC78BAF3EBE14FA3E38963AE5FD87948A749CF3071AB218710CDFC",
        "77ED16CB5E69F21FB2257A322FB94D51E1C1C8DA13A1370EAC4477351D76BD851EA28109D0970009",
        "C80272C9FAF127EC766A3A9EDA285885ECF556168DEAB2F30B4423EAAD72AA09610FB32ADEBD185D",
        "B23010173D2C272974126557777137B0B729A251771906DCB1316BF16F318750BCEDDE1641CFF4C7",
        "311894891B562DAE4E1548BB6469974F",
    );

    fn rsa() -> Provider {
        let n = (0..RSA_MODULUS.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&RSA_MODULUS[i..i + 2], 16).unwrap())
            .collect();
        let key = ProviderKey::Rs256 {
            n,
            e: vec![1, 0, 1],
        };
        Provider::new(
            "oidc",
            ProviderKind::Openid,
            "https://issuer.test",
            "game",
            vec![(Some("r1".into()), key)],
        )
        .unwrap()
    }

    #[test]
    fn provider_tokens_need_a_good_signature_issuer_audience_and_expiry() {
        let es = Es256Issuer::new();
        let other = Es256Issuer::new();
        let custom = custom();
        let openid = openid(&es);
        let good = claims("studio-backend", "game", "u1", NOW + 60);
        assert_eq!(
            custom.verify(hs256(SECRET, &good).as_bytes(), NOW),
            Ok("u1".into())
        );
        let oidc = claims("https://issuer.test", "game", "u2", NOW + 60);
        assert_eq!(
            openid.verify(es.sign(&oidc).as_bytes(), NOW),
            Ok("u2".into())
        );
        assert_eq!(
            custom.verify(hs256(&[7; 32], &good).as_bytes(), NOW),
            Err(ProviderError::BadSignature)
        );
        assert_eq!(
            openid.verify(other.sign(&oidc).as_bytes(), NOW),
            Err(ProviderError::BadSignature)
        );
        for (bad, why) in [
            (
                claims("studio-backend", "other", "u1", NOW + 60),
                ProviderError::WrongAudience,
            ),
            (
                claims("studio-backend", "game", "u1", NOW - 61),
                ProviderError::Expired,
            ),
            (
                claims("someone", "game", "u1", NOW + 60),
                ProviderError::WrongIssuer,
            ),
        ] {
            assert_eq!(custom.verify(hs256(SECRET, &bad).as_bytes(), NOW), Err(why));
        }
        for (bad, why) in [
            (
                claims("https://issuer.test", "other", "u2", NOW + 60),
                ProviderError::WrongAudience,
            ),
            (
                claims("https://issuer.test", "game", "u2", NOW - 61),
                ProviderError::Expired,
            ),
        ] {
            assert_eq!(openid.verify(es.sign(&bad).as_bytes(), NOW), Err(why));
        }
        // The algorithm comes from the configured key: an OpenID provider takes no HMAC token.
        assert_eq!(
            openid.verify(hs256(SECRET, &oidc).as_bytes(), NOW),
            Err(ProviderError::UnknownKey)
        );
        let unsigned = format!("{}.{}.", part(r#"{"alg":"none"}"#), part(&good));
        assert_eq!(
            custom.verify(unsigned.as_bytes(), NOW),
            Err(ProviderError::UnknownKey)
        );
    }

    #[test]
    fn an_rs256_openid_token_verifies_and_a_changed_one_does_not() {
        assert_eq!(
            rsa().verify(RSA_TOKEN.as_bytes(), NOW),
            Ok("rsa-user".into())
        );
        let (head, tag) = RSA_TOKEN.rsplit_once('.').unwrap();
        let flipped = if tag.starts_with('A') { "B" } else { "A" };
        let forged = format!("{head}.{flipped}{}", &tag[1..]);
        assert_eq!(
            rsa().verify(forged.as_bytes(), NOW),
            Err(ProviderError::BadSignature)
        );
    }
}
