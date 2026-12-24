//! The part of the PHP `serialize` format that an action needs.

use std::fmt;

use muesli::{ArrayKey, ObjectProperty, ObjectPropertyVisibility, Value as Raw};

use crate::Error;

/// The parser is recursive, so a limit keeps it from using up the stack.
const MAX_DEPTH: usize = 64;

/// A PHP value.
#[derive(Clone, PartialEq)]
pub enum Value {
    /// `null`
    Null,
    /// `bool`
    Bool(bool),
    /// `int`
    Int(i64),
    /// `float`
    Float(f64),
    /// `string`. The signed format can only hold UTF-8.
    Text(String),
    /// `array`, in its order.
    Array(Vec<(Key, Value)>),
    /// An object.
    Object(Object),
}

/// A key of a PHP array.
#[derive(Clone, PartialEq, Eq)]
pub enum Key {
    /// An `int` key.
    Int(i64),
    /// A `string` key.
    Text(String),
}

/// Who can see a property in PHP. The name in the serialized text depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Visibility {
    Public,
    Protected,
    Private,
}

/// A PHP object: a class name and its properties. It is only data, no code runs.
///
/// Visibility must be the same as in the PHP class. PHP keeps the default of a property that is not set here.
#[derive(Clone, PartialEq)]
pub struct Object {
    class: String,
    properties: Vec<(Visibility, String, Value)>,
}

impl Object {
    /// An object without properties. Write the full class name without a first `\`.
    #[must_use]
    pub fn new(class: impl Into<String>) -> Self {
        Self {
            class: class.into(),
            properties: Vec::new(),
        }
    }

    /// Set a public property.
    #[must_use]
    pub fn public(self, name: &str, value: impl Into<Value>) -> Self {
        self.with(Visibility::Public, name, value.into())
    }

    /// Set a protected property.
    #[must_use]
    pub fn protected(self, name: &str, value: impl Into<Value>) -> Self {
        self.with(Visibility::Protected, name, value.into())
    }

    /// Set a private property of this class. A private property of a parent class is not supported.
    #[must_use]
    pub fn private(self, name: &str, value: impl Into<Value>) -> Self {
        self.with(Visibility::Private, name, value.into())
    }

    fn with(mut self, visibility: Visibility, name: &str, value: Value) -> Self {
        self.properties.retain(|(_, other, _)| other != name);
        self.properties.push((visibility, name.to_owned(), value));
        self
    }

    /// The class name.
    #[must_use]
    pub fn class(&self) -> &str {
        &self.class
    }

    /// A property, public or not.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.properties
            .iter()
            .find(|(_, other, _)| other == name)
            .map(|(_, _, value)| value)
    }

    /// A property that holds a string.
    #[must_use]
    pub fn text(&self, name: &str) -> Option<&str> {
        self.get(name).and_then(Value::as_text)
    }

    /// The object with the property `magiclinkId`, which every action has, in the first place as in PHP.
    pub(crate) fn with_link_id(&self, id: &str) -> Self {
        let mut object = self.clone().protected("magiclinkId", id);
        object.properties.rotate_right(1);
        object
    }

    /// PHP `serialize`.
    pub(crate) fn serialize(&self) -> Result<String, Error> {
        let mut out = Vec::new();
        muesli::serialize(&mut out, &self.to_raw()?).map_err(|_| Error::MalformedAction)?;
        check_depth(&out)?;

        String::from_utf8(out).map_err(|_| Error::MalformedAction)
    }

    /// PHP `unserialize`. Call it only with text that has a good signature.
    pub(crate) fn unserialize(text: &str) -> Result<Self, Error> {
        check_depth(text.as_bytes())?;
        let raw = muesli::unserialize(text.as_bytes()).map_err(|_| Error::MalformedAction)?;

        match Value::from_raw(raw)? {
            Value::Object(object) => Ok(object),
            _ => Err(Error::MalformedAction),
        }
    }

    fn to_raw(&self) -> Result<Raw<'_>, Error> {
        // `string`, `array` and `closure` have another meaning as the type of an envelope.
        let reserved = ["string", "array", "closure"].contains(&self.class.as_str());
        if reserved || !self.class.split('\\').all(is_name) {
            return Err(Error::InvalidName);
        }

        let mut properties = Vec::with_capacity(self.properties.len());
        for (visibility, name, value) in &self.properties {
            if name.is_empty() || name.contains('\0') {
                return Err(Error::InvalidName);
            }
            properties.push(ObjectProperty {
                visibility: match visibility {
                    Visibility::Public => ObjectPropertyVisibility::Public,
                    Visibility::Protected => ObjectPropertyVisibility::Protected,
                    Visibility::Private => ObjectPropertyVisibility::Private,
                },
                name: name.as_bytes(),
                value: value.to_raw()?,
            });
        }

        Ok(Raw::Object {
            class_name: self.class.as_bytes(),
            properties,
        })
    }

    fn from_raw(class_name: &[u8], properties: Vec<ObjectProperty<'_>>) -> Result<Self, Error> {
        let property = |property: ObjectProperty<'_>| {
            let visibility = match property.visibility {
                ObjectPropertyVisibility::Public => Visibility::Public,
                ObjectPropertyVisibility::Protected => Visibility::Protected,
                ObjectPropertyVisibility::Private => Visibility::Private,
            };
            Ok((
                visibility,
                utf8(property.name)?,
                Value::from_raw(property.value)?,
            ))
        };

        Ok(Self {
            class: utf8(class_name)?,
            properties: properties
                .into_iter()
                .map(property)
                .collect::<Result<_, Error>>()?,
        })
    }
}

impl Value {
    /// The text, when this is a string.
    #[must_use]
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    fn to_raw(&self) -> Result<Raw<'_>, Error> {
        Ok(match self {
            Self::Null => Raw::Null,
            Self::Bool(flag) => Raw::Boolean(*flag),
            Self::Int(number) => Raw::Integer(*number),
            Self::Float(number) => Raw::Decimal(*number),
            Self::Text(text) => Raw::String(text.as_bytes()),
            Self::Array(items) => {
                let items = items
                    .iter()
                    .map(|(key, value)| Ok((key.to_raw(), value.to_raw()?)));
                Raw::Array(items.collect::<Result<_, Error>>()?)
            }
            Self::Object(object) => object.to_raw()?,
        })
    }

    fn from_raw(raw: Raw<'_>) -> Result<Self, Error> {
        Ok(match raw {
            Raw::Null => Self::Null,
            Raw::Boolean(flag) => Self::Bool(flag),
            Raw::Integer(number) => Self::Int(number),
            Raw::Decimal(number) => Self::Float(number),
            Raw::String(text) => Self::Text(utf8(text)?),
            Raw::Array(items) => {
                let item = |(key, value)| {
                    let key = match key {
                        ArrayKey::Integer(number) => Key::Int(number),
                        ArrayKey::String(text) => Key::Text(utf8(text)?),
                    };
                    Ok((key, Self::from_raw(value)?))
                };
                Self::Array(items.into_iter().map(item).collect::<Result<_, Error>>()?)
            }
            Raw::Object {
                class_name,
                properties,
            } => Self::Object(Object::from_raw(class_name, properties)?),
            Raw::CustomObject { .. } => return Err(Error::Unsupported("a Serializable object")),
            Raw::ValueReference(_) | Raw::ObjectReference(_) => {
                return Err(Error::Unsupported("a PHP reference"));
            }
        })
    }
}

impl Key {
    fn to_raw(&self) -> ArrayKey<'_> {
        match self {
            Self::Int(number) => ArrayKey::Integer(*number),
            Self::Text(text) => ArrayKey::String(text.as_bytes()),
        }
    }
}

macro_rules! value_from {
    ($($from:ty => $variant:ident),+ $(,)?) => {
        $(impl From<$from> for Value {
            fn from(value: $from) -> Self {
                Self::$variant(value.into())
            }
        })+
    };
}

value_from!(bool => Bool, i32 => Int, u32 => Int, i64 => Int, f64 => Float, &str => Text, String => Text, Object => Object);

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Null, Into::into)
    }
}

/// The type only: a value can hold personal data.
impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => f.write_str("Null"),
            Self::Bool(_) => f.write_str("Bool(..)"),
            Self::Int(_) => f.write_str("Int(..)"),
            Self::Float(_) => f.write_str("Float(..)"),
            Self::Text(_) => f.write_str("Text(..)"),
            Self::Array(_) => f.write_str("Array(..)"),
            Self::Object(object) => object.fmt(f),
        }
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(..)")
    }
}

impl fmt::Debug for Object {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = f.debug_struct(&self.class);
        for (_, name, value) in &self.properties {
            out.field(name, value);
        }
        out.finish()
    }
}

fn utf8(bytes: &[u8]) -> Result<String, Error> {
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|_| Error::MalformedAction)
}

/// One part of a class name: PHP allows letters, digits, `_` and all bytes from 0x80, but no digit in front.
fn is_name(part: &str) -> bool {
    !part.starts_with(|first: char| first.is_ascii_digit())
        && !part.is_empty()
        && part
            .chars()
            .all(|c| c == '_' || c.is_ascii_alphanumeric() || !c.is_ascii())
}

/// Walk over the text without recursion and count the open braces. Text inside strings does not count.
fn check_depth(text: &[u8]) -> Result<(), Error> {
    let mut depth = 0_usize;
    let mut rest = text;
    while let Some((&byte, after)) = rest.split_first() {
        rest = match byte {
            b'{' => {
                depth += 1;
                if depth > MAX_DEPTH {
                    return Err(Error::Unsupported("too many nested values"));
                }
                after
            }
            b'}' => {
                depth = depth.saturating_sub(1);
                after
            }
            b's' | b'O' | b'C' => skip_sized(after).ok_or(Error::MalformedAction)?,
            _ => after,
        };
    }

    Ok(())
}

/// Skip `:<size>:"<size bytes>"`.
fn skip_sized(text: &[u8]) -> Option<&[u8]> {
    let text = text.strip_prefix(b":")?;
    let digits = text.iter().position(|byte| !byte.is_ascii_digit())?;
    let size: usize = std::str::from_utf8(text.get(..digits)?)
        .ok()?
        .parse()
        .ok()?;

    text.get(digits..)?
        .strip_prefix(b":\"")?
        .get(size..)?
        .strip_prefix(b"\"")
}
