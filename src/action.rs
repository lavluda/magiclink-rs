use std::fmt;

use serde_json::Value as Json;

use crate::envelope::ascii_json;
use crate::php::{Key, Object, Value};
use crate::{AppKey, Envelope, Error};

const LOGIN: &str = r"MagicLink\Actions\LoginAction";
const RESPOND: &str = r"MagicLink\Actions\ResponseAction";
const DOWNLOAD: &str = r"MagicLink\Actions\DownloadFileAction";
const INLINE: &str = r"MagicLink\Actions\InlineFileAction";
const REDIRECT: &str = r"Illuminate\Http\RedirectResponse";
const SYMFONY_REDIRECT: &str = r"Symfony\Component\HttpFoundation\RedirectResponse";
const HEADERS: &str = r"Symfony\Component\HttpFoundation\ResponseHeaderBag";

/// What a link does. The program that opens the link does the work: this is only the description.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Action {
    /// Log a user in, then give a response (`LoginAction`).
    Login(Login),
    /// Give a response (`ResponseAction`).
    Respond(Response),
    /// Send a file as a download (`DownloadFileAction`).
    Download(File),
    /// Show a file in the browser (`InlineFileAction`).
    Inline(File),
    /// Any other PHP action class with its properties.
    Custom(Object),
}

impl Action {
    /// Sign the action for the column `action` of the link with this id.
    ///
    /// # Errors
    ///
    /// The action cannot be written: see the `Invalid` variants of [`Error`].
    pub fn seal(&self, link_id: &str, key: &AppKey) -> Result<String, Error> {
        let object = match self {
            Self::Login(login) => login.to_object(LOGIN, key)?,
            Self::Respond(response) => {
                Object::new(RESPOND).protected("httpResponse", response.seal(key)?)
            }
            Self::Download(file) => file.to_object(DOWNLOAD),
            Self::Inline(file) => file.to_object(INLINE),
            Self::Custom(object) => object.clone(),
        }
        .with_link_id(link_id);

        Ok(Envelope::seal(object.class(), &object.serialize()?, key))
    }

    /// Read the column `action` of a link. Nothing is parsed as PHP before the signature is good.
    ///
    /// # Errors
    ///
    /// See [`Error`].
    pub fn open(text: &str, key: &AppKey) -> Result<Self, Error> {
        let object = open_object(&Envelope::open(text, key)?)?;

        Ok(match object.class() {
            LOGIN => Self::Login(Login::from_object(&object, key)?),
            RESPOND => Self::Respond(response_of(&object, key)?),
            DOWNLOAD => Self::Download(File::from_object(&object)?),
            INLINE => Self::Inline(File::from_object(&object)?),
            _ => Self::Custom(object),
        })
    }
}

/// The object of an envelope. Its class must be the signed type.
fn open_object(envelope: &Envelope) -> Result<Object, Error> {
    let object = Object::unserialize(envelope.value())?;

    if object.class() == envelope.kind() {
        Ok(object)
    } else {
        Err(Error::MalformedAction)
    }
}

fn response_of(object: &Object, key: &AppKey) -> Result<Response, Error> {
    Response::open(
        object.text("httpResponse").ok_or(Error::MalformedAction)?,
        key,
    )
}

/// The key of a user, `getAuthIdentifier()` in PHP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserId {
    /// A number.
    Int(i64),
    /// Text, such as a UUID.
    Text(String),
}

/// Log a user in, then give a response.
#[derive(Debug, Clone, PartialEq)]
pub struct Login {
    /// The user.
    pub user_id: UserId,
    /// The Laravel guard. `None` is the default guard.
    pub guard: Option<String>,
    /// Keep the user logged in after the browser closes.
    pub remember: bool,
    /// What the visitor gets after the login.
    pub response: Response,
}

impl Login {
    /// The login as an object of a PHP class that extends `LoginAction`, for [`Action::Custom`].
    ///
    /// # Errors
    ///
    /// The response cannot be written: see [`Response::seal`].
    pub fn to_object(&self, class: &str, key: &AppKey) -> Result<Object, Error> {
        let user_id: Value = match &self.user_id {
            UserId::Int(id) => (*id).into(),
            UserId::Text(id) => id.as_str().into(),
        };

        Ok(Object::new(class)
            .protected("httpResponse", self.response.seal(key)?)
            .protected("authIdentifier", user_id)
            .protected("guard", self.guard.as_deref())
            .protected("remember", self.remember))
    }

    /// Read an object of `LoginAction` or of a PHP class that extends it.
    ///
    /// # Errors
    ///
    /// [`Error::MalformedAction`], or the response cannot be read: see [`Response::open`].
    pub fn from_object(object: &Object, key: &AppKey) -> Result<Self, Error> {
        Ok(Self {
            user_id: match object.get("authIdentifier") {
                Some(Value::Int(id)) => UserId::Int(*id),
                Some(Value::Text(id)) => UserId::Text(id.clone()),
                _ => return Err(Error::MalformedAction),
            },
            guard: optional_text(object, "guard")?,
            remember: match object.get("remember") {
                None => false,
                Some(Value::Bool(remember)) => *remember,
                Some(_) => return Err(Error::MalformedAction),
            },
            response: response_of(object, key)?,
        })
    }
}

/// What the visitor gets.
///
/// PHP calls a [`Text`](Self::Text) or [`Json`](Self::Json) response that is the name of a PHP function or a
/// `[class, method]` pair. Never let a visitor choose the whole content of one.
#[derive(Clone, PartialEq)]
#[non_exhaustive]
pub enum Response {
    /// Go to another URL.
    Redirect {
        /// The target. It can be a path.
        url: String,
        /// 201, 301, 302, 303, 307 or 308.
        status: u16,
    },
    /// Text, HTML for a browser.
    Text(String),
    /// A JSON array or object, an `array` in PHP.
    Json(Json),
    /// Any other PHP response object.
    Object(Object),
}

impl Response {
    /// A redirect with status 302.
    #[must_use]
    pub fn redirect(url: impl Into<String>) -> Self {
        Self::Redirect {
            url: url.into(),
            status: 302,
        }
    }

    /// Sign the response, as PHP keeps it in the property `httpResponse`.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidRedirect`], [`Error::InvalidJson`] and [`Error::InvalidName`].
    pub fn seal(&self, key: &AppKey) -> Result<String, Error> {
        let object = match self {
            Self::Text(text) => return Ok(Envelope::seal("string", text, key)),
            Self::Json(json) if json.is_array() || json.is_object() => {
                return Ok(Envelope::seal("array", &ascii_json(json), key));
            }
            Self::Json(_) => return Err(Error::InvalidJson),
            Self::Redirect { url, status } => &redirect_object(url, *status)?,
            Self::Object(object) => object,
        };

        Ok(Envelope::seal(object.class(), &object.serialize()?, key))
    }

    /// Read a signed response. A PHP closure gives [`Error::Unsupported`].
    ///
    /// # Errors
    ///
    /// See [`Error`].
    pub fn open(text: &str, key: &AppKey) -> Result<Self, Error> {
        let envelope = Envelope::open(text, key)?;
        match envelope.kind() {
            "string" => return Ok(Self::Text(envelope.value().to_owned())),
            "array" => {
                let json =
                    serde_json::from_str(envelope.value()).map_err(|_| Error::MalformedAction)?;
                return Ok(Self::Json(json));
            }
            "closure" => return Err(Error::Unsupported("a PHP closure")),
            _ => {}
        }

        let object = open_object(&envelope)?;
        if ![REDIRECT, SYMFONY_REDIRECT].contains(&object.class()) {
            return Ok(Self::Object(object));
        }
        match (object.text("targetUrl"), object.get("statusCode")) {
            (Some(url), Some(Value::Int(status))) => Ok(Self::Redirect {
                url: url.to_owned(),
                status: u16::try_from(*status).map_err(|_| Error::MalformedAction)?,
            }),
            _ => Err(Error::MalformedAction),
        }
    }
}

/// The variant only: a URL or a text can hold a secret.
impl fmt::Debug for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Redirect { status, .. } => f
                .debug_struct("Redirect")
                .field("status", status)
                .finish_non_exhaustive(),
            Self::Text(_) => f.write_str("Text(..)"),
            Self::Json(_) => f.write_str("Json(..)"),
            Self::Object(object) => f.debug_tuple("Object").field(object).finish(),
        }
    }
}

/// A file on a Laravel filesystem disk.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct File {
    /// The path on the disk.
    pub path: String,
    /// The file name for the visitor. `None` is the name in the path.
    pub name: Option<String>,
    /// More response headers.
    pub headers: Vec<(String, String)>,
    /// The disk. `None` is the default disk.
    pub disk: Option<String>,
}

impl File {
    fn to_object(&self, class: &str) -> Object {
        let headers = self
            .headers
            .iter()
            .map(|(name, value)| (Key::Text(name.clone()), value.as_str().into()));

        Object::new(class)
            .protected("path", self.path.as_str())
            .protected("name", self.name.as_deref())
            .protected("headers", Value::Array(headers.collect()))
            .protected("disk", self.disk.as_deref())
    }

    fn from_object(object: &Object) -> Result<Self, Error> {
        let header = |(name, value): &(Key, Value)| match (name, value) {
            (Key::Text(name), Value::Text(value)) => Ok((name.clone(), value.clone())),
            (Key::Text(name), Value::Int(value)) => Ok((name.clone(), value.to_string())),
            _ => Err(Error::Unsupported("a header that is not text")),
        };

        Ok(Self {
            path: object
                .text("path")
                .ok_or(Error::MalformedAction)?
                .to_owned(),
            name: optional_text(object, "name")?,
            headers: match object.get("headers") {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::Array(headers)) => {
                    headers.iter().map(header).collect::<Result<_, _>>()?
                }
                Some(_) => return Err(Error::MalformedAction),
            },
            disk: optional_text(object, "disk")?,
        })
    }
}

impl fmt::Debug for File {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("File")
            .field("disk", &self.disk)
            .finish_non_exhaustive()
    }
}

fn optional_text(object: &Object, name: &str) -> Result<Option<String>, Error> {
    match object.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Text(text)) => Ok(Some(text.clone())),
        Some(_) => Err(Error::MalformedAction),
    }
}

/// An `Illuminate\Http\RedirectResponse` as its constructor makes it, without the `Date` header.
fn redirect_object(url: &str, status: u16) -> Result<Object, Error> {
    let status_text = match status {
        201 => "Created",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        _ => return Err(Error::InvalidRedirect),
    };
    if url.is_empty() || url.chars().any(char::is_control) {
        return Err(Error::InvalidRedirect);
    }

    let map = |items: &[(&str, Value)]| {
        Value::Array(
            items
                .iter()
                .map(|(key, value)| (Key::Text((*key).to_owned()), value.clone()))
                .collect(),
        )
    };
    let list = |text: &str| Value::Array(vec![(Key::Int(0), text.into())]);
    let mut headers = vec![
        ("location", list(url)),
        ("content-type", list("text/html; charset=utf-8")),
    ];
    let mut names = vec![
        ("location", "Location".into()),
        ("content-type", "Content-Type".into()),
    ];
    let mut cache = vec![];
    // Browsers may keep a 301.
    if status != 301 {
        headers.insert(0, ("cache-control", list("no-cache, private")));
        names.insert(0, ("cache-control", "Cache-Control".into()));
        cache = vec![("no-cache", true.into()), ("private", true.into())];
    }
    let headers = Object::new(HEADERS)
        .protected("headers", map(&headers))
        .protected("cacheControl", map(&[]))
        .protected("computedCacheControl", map(&cache))
        .protected("cookies", map(&[]))
        .protected("headerNames", map(&names));

    Ok(Object::new(REDIRECT)
        .public("headers", headers)
        .protected("content", redirect_page(url))
        .protected("version", "1.0")
        .protected("statusCode", i64::from(status))
        .protected("statusText", status_text)
        .protected("charset", Value::Null)
        .protected("targetUrl", url)
        .protected("request", Value::Null)
        .protected("session", Value::Null)
        .public("original", Value::Null)
        .public("exception", Value::Null))
}

fn redirect_page(url: &str) -> String {
    let url = url
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#039;");

    format!(
        r#"<!DOCTYPE html>
<html>
    <head>
        <meta charset="UTF-8" />
        <meta http-equiv="refresh" content="0;url='{url}'" />

        <title>Redirecting to {url}</title>
    </head>
    <body>
        Redirecting to <a href="{url}">{url}</a>.
    </body>
</html>"#
    )
}
