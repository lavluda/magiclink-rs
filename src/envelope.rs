use std::fmt::{self, Write};

use base64::Engine;
use base64::alphabet;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD};
use hmac::{Hmac, KeyInit, Mac};
use serde_json::Value;
use sha2::Sha256;

use crate::Error;

/// PHP `base64_decode` accepts a key without padding and ignores bits after the last byte.
const ANY_PADDING: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

/// The key that signs actions: the `APP_KEY` of a Laravel application, or another long random text.
#[derive(Clone)]
pub struct AppKey(Hmac<Sha256>);

impl AppKey {
    /// Read a key. After the prefix `base64:` comes base64, any other text is the key itself.
    ///
    /// # Errors
    ///
    /// [`Error::EmptyKey`] and [`Error::InvalidKey`].
    pub fn parse(text: &str) -> Result<Self, Error> {
        let bytes = match text.strip_prefix("base64:") {
            Some(encoded) => ANY_PADDING.decode(encoded).map_err(|_| Error::InvalidKey)?,
            None => text.as_bytes().to_vec(),
        };
        if bytes.is_empty() {
            return Err(Error::EmptyKey);
        }

        Hmac::new_from_slice(&bytes)
            .map(Self)
            .map_err(|_| Error::InvalidKey)
    }

    fn mac(&self, kind: &str, value: &str) -> Hmac<Sha256> {
        self.0.clone().chain_update(value).chain_update(kind)
    }
}

impl fmt::Debug for AppKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AppKey(..)")
    }
}

/// Signed text: `{"type", "value", "signed"}`, where `signed` is the HMAC-SHA256 of the value and then the type.
///
/// [`Action`](crate::Action) uses it. Use it directly for a type of your own that no PHP program must open.
#[derive(Clone, PartialEq, Eq)]
pub struct Envelope {
    kind: String,
    value: String,
}

impl Envelope {
    /// Sign a value.
    #[must_use]
    pub fn seal(kind: &str, value: &str, key: &AppKey) -> String {
        let signed = STANDARD.encode(key.mac(kind, value).finalize().into_bytes());
        let quote = |text: &str| ascii_json(&Value::from(text));

        format!(
            r#"{{"type":{},"value":{},"signed":{}}}"#,
            quote(kind),
            quote(value),
            quote(&signed)
        )
    }

    /// Check the signature and give the content.
    ///
    /// # Errors
    ///
    /// [`Error::BadSignature`], [`Error::MalformedAction`] and [`Error::UnsignedAction`].
    pub fn open(text: &str, key: &AppKey) -> Result<Self, Error> {
        let Ok(Value::Object(mut fields)) = serde_json::from_str(text) else {
            // `Tzo` is base64 of `O:`, the old format on PostgreSQL.
            let unsigned = text.starts_with("O:") || text.starts_with("Tzo");
            return Err(if unsigned {
                Error::UnsignedAction
            } else {
                Error::MalformedAction
            });
        };
        let mut field = |name, default: &str| match fields.remove(name) {
            None | Some(Value::Null) => Ok(default.to_owned()),
            Some(Value::String(text)) => Ok(text),
            Some(_) => Err(Error::MalformedAction),
        };
        let (kind, value) = (field("type", "string")?, field("value", "")?);
        let signature = STANDARD
            .decode(field("signed", "")?)
            .map_err(|_| Error::BadSignature)?;

        // `verify_slice` compares in constant time.
        key.mac(&kind, &value)
            .verify_slice(&signature)
            .map_err(|_| Error::BadSignature)?;

        Ok(Self { kind, value })
    }

    /// The type: `string`, `array`, `closure`, a PHP class name or a type of your own.
    #[must_use]
    pub fn kind(&self) -> &str {
        &self.kind
    }

    /// The signed value.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }
}

impl fmt::Debug for Envelope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Envelope")
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

/// JSON as PHP `json_encode` writes it: only ASCII, so any database character set can store it.
pub(crate) fn ascii_json(value: &Value) -> String {
    let mut out = String::new();
    for character in value.to_string().chars() {
        match character {
            '/' => out.push_str("\\/"),
            _ if character.is_ascii() => out.push(character),
            _ => {
                for unit in character.encode_utf16(&mut [0; 2]) {
                    // Writing to a String cannot fail.
                    write!(out, "\\u{unit:04x}").unwrap_or_default();
                }
            }
        }
    }

    out
}
