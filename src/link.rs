use std::fmt;

use bcrypt::Version;
use subtle::ConstantTimeEq;

use crate::{Action, AppKey, Error, Refused};

/// How many attempts for the access code of one link are compared before [`Refused::TooManyAttempts`].
pub const MAX_ATTEMPTS: u32 = 5;
const TOKEN_LENGTH: usize = 64;
/// The default of Laravel.
const BCRYPT_COST: u32 = 12;

/// One row of the table `magic_links`. The caller loads and stores it.
#[derive(Clone, PartialEq, Eq)]
pub struct Link {
    /// A UUID, the primary key.
    pub id: String,
    /// The secret of the link.
    pub token: String,
    /// The signed action: see [`Action::open`].
    pub action: String,
    /// How often the link was used.
    pub num_visits: u32,
    /// How often the link may be used. `None` is no limit. The column of the PHP package holds at most 255.
    pub max_visits: Option<u32>,
    /// The last second in which the link is valid, in Unix time. `None` is no limit.
    pub available_at: Option<i64>,
    /// The bcrypt hash of the access code.
    pub access_code: Option<String>,
}

impl Link {
    /// Make a link with a new id and token.
    ///
    /// # Errors
    ///
    /// [`Error::Random`], or the action cannot be written: see [`Action::seal`].
    pub fn new(
        action: &Action,
        key: &AppKey,
        available_at: Option<i64>,
        max_visits: Option<u32>,
    ) -> Result<Self, Error> {
        let id = random_uuid()?;

        Ok(Self {
            token: random_token()?,
            action: action.seal(&id, key)?,
            id,
            num_visits: 0,
            max_visits,
            available_at,
            access_code: None,
        })
    }

    /// Ask for an access code before the link works. This is slow on purpose: do not run it on an async thread.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidAccessCode`] and [`Error::Random`].
    pub fn with_access_code(mut self, code: &str) -> Result<Self, Error> {
        if ["", "0"].contains(&code) || code.len() > 72 || code.contains(['|', '\0']) {
            return Err(Error::InvalidAccessCode);
        }
        let hash = bcrypt::hash_with_result(code, BCRYPT_COST).map_err(|_| Error::Random)?;
        // Laravel refuses the other prefixes, although the algorithm is the same.
        self.access_code = Some(hash.format_for_version(Version::TwoY));

        Ok(self)
    }

    /// `<id>:<token>`, for an API that does not use the URL.
    #[must_use]
    pub fn full_token(&self) -> String {
        format!("{}:{}", self.id, self.token)
    }

    /// `<prefix>/<id>%3A<token>`. The prefix is the full URL of the route, such as `https://app.test/magiclink`.
    #[must_use]
    pub fn url(&self, prefix: &str) -> String {
        format!(
            "{}/{}%3A{}",
            prefix.trim_end_matches('/'),
            self.id,
            self.token
        )
    }

    /// Check if a visitor may use the link at the Unix time `now`.
    ///
    /// `Ok` does not use up a visit. Count it with one conditional `UPDATE`, and run the action only when that
    /// changed the row. If not, another request took the last visit.
    ///
    /// Call this without a guess first. Only after [`Refused::AccessCodeRequired`] count an attempt and call it
    /// again with a [`Guess`], so that a visitor without the token cannot lock the link. Comparing a code is slow
    /// on purpose: do not run it on an async thread.
    ///
    /// # Errors
    ///
    /// The reason why the link may not be used.
    pub fn check(
        &self,
        token: &LinkToken,
        guess: Option<Guess<'_>>,
        now: i64,
    ) -> Result<(), Refused> {
        if self.token.is_empty()
            || !bool::from(self.token.as_bytes().ct_eq(token.secret.as_bytes()))
        {
            return Err(Refused::WrongToken);
        }
        if self.available_at.is_some_and(|last| last < now) {
            return Err(Refused::Expired);
        }
        if self.max_visits.is_some_and(|max| max <= self.num_visits) {
            return Err(Refused::UsedUp);
        }
        let Some(hash) = &self.access_code else {
            return Ok(());
        };
        let guess = guess.ok_or(Refused::AccessCodeRequired)?;
        if guess.attempt > MAX_ATTEMPTS {
            return Err(Refused::TooManyAttempts);
        }

        match bcrypt::verify(guess.code, hash) {
            Ok(true) => Ok(()),
            Ok(false) => Err(Refused::WrongAccessCode),
            Err(_) => Err(Refused::UnsupportedAccessCodeHash),
        }
    }
}

impl fmt::Debug for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Link")
            .field("id", &self.id)
            .field("num_visits", &self.num_visits)
            .field("max_visits", &self.max_visits)
            .field("available_at", &self.available_at)
            .finish_non_exhaustive()
    }
}

/// An access code that a visitor sends, and which attempt it is.
///
/// This crate stores nothing, so it cannot count. Short codes are quickly found without a limit.
#[derive(Clone, Copy)]
pub struct Guess<'a> {
    /// The code.
    pub code: &'a str,
    /// The number of attempts for this link in the last minutes, this one included: the first is 1. Count it in
    /// one atomic step before the check, per link and not per IP address.
    pub attempt: u32,
}

impl fmt::Debug for Guess<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Guess")
            .field("attempt", &self.attempt)
            .finish_non_exhaustive()
    }
}

/// The text `<id>:<token>` that a visitor sends.
#[derive(Clone)]
pub struct LinkToken {
    id: String,
    secret: String,
}

impl LinkToken {
    /// Read `<id>:<token>` or `<id>%3A<token>`. `None` when the id is not a UUID or the token is
    /// empty. As in PHP, a third part is ignored.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.replacen("%3A", ":", 1).replacen("%3a", ":", 1);
        let mut parts = text.split(':');
        let (id, secret) = (parts.next()?, parts.next()?);

        (is_uuid(id) && !secret.is_empty()).then(|| Self {
            id: id.to_owned(),
            secret: secret.to_owned(),
        })
    }

    /// The id of the row to load. It is input of the visitor: bind it as a query parameter.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }
}

impl fmt::Debug for LinkToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LinkToken")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// PostgreSQL gives an error for a query with an id that is not a UUID.
fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

/// Letters and digits, like `Str::random` in Laravel.
fn random_token() -> Result<String, Error> {
    const ALPHABET: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut token = String::with_capacity(TOKEN_LENGTH);
    let mut bytes = [0; TOKEN_LENGTH];
    while token.len() < TOKEN_LENGTH {
        getrandom::fill(&mut bytes).map_err(|_| Error::Random)?;
        // 248 is a multiple of 62. The higher bytes would make some characters more likely.
        let characters = bytes.iter().filter(|byte| **byte < 248);
        let characters = characters.filter_map(|byte| ALPHABET.get(usize::from(byte % 62)));
        token.extend(
            characters
                .map(|character| char::from(*character))
                .take(TOKEN_LENGTH - token.len()),
        );
    }

    Ok(token)
}

/// A UUID of version 4.
fn random_uuid() -> Result<String, Error> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| Error::Random)?;
    let bits = u128::from_be_bytes(bytes) & !(0xf << 76) & !(0b11 << 62) | (4 << 76) | (0b10 << 62);
    let hex = format!("{bits:032x}");
    let part = |range| hex.get(range).unwrap_or_default();

    Ok([
        part(0..8),
        part(8..12),
        part(12..16),
        part(16..20),
        part(20..32),
    ]
    .join("-"))
}
