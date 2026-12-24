/// A link cannot be made or its action cannot be read. No variant holds a key, a token or stored text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The key has no bytes.
    #[error("the application key is missing or empty")]
    EmptyKey,
    /// The text after `base64:` is not base64.
    #[error("the application key is not valid base64")]
    InvalidKey,
    /// The action is a PHP object without a signature, as version 2.24.1 of the PHP package and older stored it.
    #[error("the action has the old format without a signature")]
    UnsignedAction,
    /// The signature is missing or does not belong to this type, value and key.
    #[error("the signature of the action is wrong")]
    BadSignature,
    /// The action is not in the expected format.
    #[error("the action is malformed")]
    MalformedAction,
    /// The action is signed and PHP can read it, but it holds something that this crate cannot express.
    #[error("the action holds {0}, which is not supported")]
    Unsupported(&'static str),
    /// A class or property name that PHP does not allow.
    #[error("a PHP class or property name is not valid")]
    InvalidName,
    /// The redirect has no URL, a control character in the URL, or a status that is not a redirect.
    #[error("the redirect URL or status is not valid")]
    InvalidRedirect,
    /// A JSON response must be an array or an object.
    #[error("the JSON response is not an array or an object")]
    InvalidJson,
    /// The access code is `""` or `"0"`, is longer than 72 bytes, or has a `|` or a NUL. Not every PHP version accepts those.
    #[error("the access code is empty, too long or has a character that is not allowed")]
    InvalidAccessCode,
    /// The random source of the operating system failed.
    #[error("the random source of the operating system failed")]
    Random,
}

/// Why a link may not be used. Do not tell the visitor more than "not valid", except for the access code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Refused {
    /// The secret in the URL is not the secret of the link.
    #[error("the token is wrong")]
    WrongToken,
    /// `available_at` is in the past.
    #[error("the link has expired")]
    Expired,
    /// The link has no visits left.
    #[error("the link is used up")]
    UsedUp,
    /// The link needs an access code and none was given. Ask the visitor for it.
    #[error("the link needs an access code")]
    AccessCodeRequired,
    /// Too many attempts for this link. The code was not compared. Answer with status 429.
    #[error("too many attempts for the access code")]
    TooManyAttempts,
    /// The access code is wrong. Keep the attempt counted.
    #[error("the access code is wrong")]
    WrongAccessCode,
    /// The stored hash is not bcrypt.
    #[error("the stored access code is not a bcrypt hash")]
    UnsupportedAccessCodeHash,
}
