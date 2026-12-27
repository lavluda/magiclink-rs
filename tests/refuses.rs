//! Wrong, changed and malformed input gives an error and never a panic.

mod common;

use common::{KEY, LATEST, NOW, php_link};
use magiclink::php::{Key, Object, Value};
use magiclink::{
    Action, AppKey, Envelope, Error, File, Guess, Link, LinkToken, Login, MAX_ATTEMPTS, Refused,
    Response, UserId,
};
use serde_json::json;

fn key() -> AppKey {
    AppKey::parse(KEY).unwrap()
}

fn text(text: &str) -> Action {
    Action::Respond(Response::Text(text.into()))
}

fn guess(code: &str, attempt: u32) -> Option<Guess<'_>> {
    Some(Guess { code, attempt })
}

fn link() -> Link {
    Link::new(&text("x"), &key(), None, None).unwrap()
}

#[test]
fn keys_must_have_content() {
    for empty in ["", "base64:"] {
        assert_eq!(AppKey::parse(empty).unwrap_err(), Error::EmptyKey);
    }
    for invalid in [
        "base64:*",
        "base64:AAEC AwQF",
        "base64:A",
        "base64:AAECAwQF\n",
    ] {
        assert_eq!(AppKey::parse(invalid).unwrap_err(), Error::InvalidKey);
    }

    // The same bytes, with and without base64 and its padding, and with bits that PHP ignores.
    let sealed = Envelope::seal("a", "b", &AppKey::parse("secret!").unwrap());
    for same in [
        "base64:c2VjcmV0IQ==",
        "base64:c2VjcmV0IQ",
        "base64:c2VjcmV0IR==",
    ] {
        assert!(Envelope::open(&sealed, &AppKey::parse(same).unwrap()).is_ok());
    }
}

#[test]
fn a_changed_envelope_is_refused() {
    let action = php_link(LATEST, "login").action;
    let bad = |text: &str| assert_eq!(Action::open(text, &key()).unwrap_err(), Error::BadSignature);

    bad(&action.replacen("LoginAction", "ResponseAction", 1));
    bad(&action.replacen("i:42;", "i:43;", 1));

    let fields: serde_json::Value = serde_json::from_str(&action).unwrap();
    for signature in [
        "",
        "AAAA",
        "not base64",
        &"A".repeat(43),
        &format!("{}=", "A".repeat(43)),
    ] {
        let mut fields = fields.clone();
        fields["signed"] = signature.into();
        bad(&fields.to_string());
    }
    let mut unsigned = fields.clone();
    unsigned.as_object_mut().unwrap().remove("signed");
    bad(&unsigned.to_string());

    let other = AppKey::parse("another key").unwrap();
    assert_eq!(
        Action::open(&action, &other).unwrap_err(),
        Error::BadSignature
    );
}

#[test]
fn a_changed_inner_response_is_refused() {
    let object = Object::new(r"MagicLink\Actions\ResponseAction");
    let other = AppKey::parse("another key").unwrap();
    let inner = Response::redirect("https://evil.test")
        .seal(&other)
        .unwrap();
    let sealed = Action::Custom(object.protected("httpResponse", inner))
        .seal("id", &key())
        .unwrap();

    assert_eq!(
        Action::open(&sealed, &key()).unwrap_err(),
        Error::BadSignature
    );
}

#[test]
fn old_unsigned_actions_are_refused() {
    let plain = r#"O:32:"MagicLink\Actions\ResponseAction":0:{}"#;
    let on_postgres = "TzozMjoiTWFnaWNMaW5rXEFjdGlvbnNcUmVzcG9uc2VBY3Rpb24iOjA6e30=";
    for old in [plain, on_postgres] {
        assert_eq!(
            Action::open(old, &key()).unwrap_err(),
            Error::UnsignedAction
        );
    }
}

#[test]
fn malformed_envelopes_are_refused() {
    for bad in [
        "",
        "{",
        "null",
        "[]",
        "5",
        "\"x\"",
        "{}x",
        "\0",
        "🎉",
        r#"{"type":1}"#,
        r#"{"value":[]}"#,
    ] {
        assert_eq!(
            Action::open(bad, &key()).unwrap_err(),
            Error::MalformedAction,
            "{bad}"
        );
    }
    assert_eq!(Action::open("{}", &key()).unwrap_err(), Error::BadSignature);
    assert!(Action::open(&"[".repeat(100_000), &key()).is_err());
}

#[test]
fn malformed_php_with_a_good_signature_is_refused() {
    let class = r"App\A";
    let deep = format!(r#"O:5:"App\A":1:{{s:1:"a";{}"#, "a:1:{i:0;".repeat(200_000));
    for bad in [
        "",
        "N;",
        "i:1;",
        "s:5:\"App\\A\";",
        "O:5:\"App\\A\":1:{}",
        "O:5:\"App\\A\":0:{}x",
        "O:5:\"App\\B\":0:{}",
        "O:99:\"App\\A\":0:{}",
        "O:5:\"App\\A\":99999999999:{}",
        "O:99999999999999999999999:\"App\\A\":0:{}",
        "O:5:\"App\\A\":1:{s:1:\"a\";s:1:\"ü\";}",
        "O:5:\"App\\A\":1:{s:1:\"a\";i:99999999999999999999;}",
        "O:5:\"App\\A\":1:{s:1:\"a\";r:1;}",
        "O:5:\"App\\A\":1:{s:1:\"a\";R:1;}",
        "O:5:\"App\\A\":1:{s:1:\"a\";C:1:\"B\":2:{xx}}",
        "O:5:\"App\\A\":1:{s:1:\"a\";E:3:\"B:C\";}",
        "O:5:\"App\\A\":1:{i:0;i:1;}",
        &deep,
    ] {
        assert!(
            Action::open(&Envelope::seal(class, bad, &key()), &key()).is_err(),
            "{:.60}",
            bad
        );
    }
}

/// Cut and change a real action at each place, then sign it, so that the parser sees it.
#[test]
fn damaged_php_never_panics() {
    let sealed = php_link(LATEST, "custom").action;
    let envelope = Envelope::open(&sealed, &key()).unwrap();
    for (index, character) in envelope.value().char_indices() {
        let (before, after) = envelope.value().split_at(index);
        let after = &after[character.len_utf8()..];
        for damaged in [
            before.to_owned(),
            format!("{before}{after}"),
            format!("{before}9{after}"),
        ] {
            drop(Action::open(
                &Envelope::seal(envelope.kind(), &damaged, &key()),
                &key(),
            ));
        }
    }
}

#[test]
fn package_actions_with_wrong_properties_are_refused() {
    let response = || Response::Text("x".into()).seal(&key()).unwrap();
    let login =
        || Object::new(r"MagicLink\Actions\LoginAction").protected("httpResponse", response());
    let file = || Object::new(r"MagicLink\Actions\InlineFileAction").protected("path", "x");
    for object in [
        Object::new(r"MagicLink\Actions\ResponseAction"),
        login(),
        login().protected("authIdentifier", true),
        login().protected("authIdentifier", 1).protected("guard", 1),
        login()
            .protected("authIdentifier", 1)
            .protected("remember", 1),
        file().protected("path", 1),
        file().protected("headers", "x"),
        file().protected("headers", Value::Array(vec![(Key::Int(0), "x".into())])),
        file().protected("disk", 1),
    ] {
        let sealed = Action::Custom(object.clone()).seal("id", &key()).unwrap();
        assert!(Action::open(&sealed, &key()).is_err(), "{object:?}");
    }

    let kind = r"Illuminate\Http\RedirectResponse";
    let no_target = Envelope::seal(kind, &format!("O:32:\"{kind}\":0:{{}}"), &key());
    assert_eq!(
        Response::open(&no_target, &key()).unwrap_err(),
        Error::MalformedAction
    );
    let no_json = Envelope::seal("array", "{", &key());
    assert_eq!(
        Response::open(&no_json, &key()).unwrap_err(),
        Error::MalformedAction
    );
}

#[test]
fn actions_that_php_cannot_read_are_not_written() {
    let seal = |action: Action| action.seal("id", &key()).unwrap_err();
    for class in [
        "", "string", "array", "closure", "a b", r"\App\A", r"App\\A", "rust:x", "9A", "A\0",
    ] {
        assert_eq!(
            seal(Action::Custom(Object::new(class))),
            Error::InvalidName,
            "{class}"
        );
    }
    for name in ["", "\0*\0x"] {
        assert_eq!(
            seal(Action::Custom(Object::new("A").public(name, 1))),
            Error::InvalidName
        );
    }
    for (url, status) in [("", 302), ("/a\r\nX: y", 302), ("/", 200), ("/", 304)] {
        let redirect = Response::Redirect {
            url: url.into(),
            status,
        };
        assert_eq!(seal(Action::Respond(redirect)), Error::InvalidRedirect);
    }
    assert_eq!(
        seal(Action::Respond(Response::Json(json!("x")))),
        Error::InvalidJson
    );

    let nested = |depth| {
        let value = (0..depth).fold(Value::Null, |value, _| {
            Value::Array(vec![(Key::Int(0), value)])
        });
        Action::Custom(Object::new("A").public("a", value))
    };
    assert!(matches!(seal(nested(64)), Error::Unsupported(_)));
    // The deepest value that is allowed fits on the small stack of a test thread.
    let sealed = nested(63).seal("id", &key()).unwrap();
    assert!(Action::open(&sealed, &key()).is_ok());
}

#[test]
fn tokens_are_checked() {
    let link = link();
    let token = |text: &str| LinkToken::parse(text).unwrap();
    let id = &link.id;
    let secret = &link.token;

    assert_eq!(link.check(&token(&link.full_token()), None, NOW), Ok(()));
    assert_eq!(
        link.check(&token(&format!("{id}%3a{secret}:more")), None, NOW),
        Ok(())
    );
    for wrong in [
        "x",
        &secret[1..],
        &format!("{secret}x"),
        &secret.replace(char::is_alphabetic, "0"),
    ] {
        assert_eq!(
            link.check(&token(&format!("{id}:{wrong}")), None, NOW),
            Err(Refused::WrongToken)
        );
    }
    for bad in [
        "",
        ":",
        "%3A",
        "id",
        "id:",
        ":secret",
        "id::secret",
        "🎉",
        "id:secret",
        "%:x",
        &format!("{}:{secret}", "a".repeat(36)),
        &format!("{}ü:{secret}", &id[..34]),
        &format!("{id}\n:{secret}"),
    ] {
        assert!(LinkToken::parse(bad).is_none(), "{bad}");
    }

    let empty = Link {
        token: String::new(),
        ..link.clone()
    };
    assert_eq!(
        empty.check(&token(&link.full_token()), None, NOW),
        Err(Refused::WrongToken)
    );
}

#[test]
fn new_links_are_random_and_well_formed() {
    let (first, second) = (link(), link());
    assert_ne!((&first.id, &first.token), (&second.id, &second.token));
    assert_eq!(first.token.len(), 64);
    assert!(
        first
            .token
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
    );

    let parts: Vec<_> = first.id.split('-').map(str::len).collect();
    assert_eq!(parts, [8, 4, 4, 4, 12]);
    assert_eq!(&first.id[14..15], "4");
    assert!(["8", "9", "a", "b"].contains(&&first.id[19..20]));
}

#[test]
fn access_codes_are_checked() {
    let long = "x".repeat(73);
    for bad in ["", "0", "a|b", "a\0b", &long] {
        assert_eq!(
            link().with_access_code(bad).unwrap_err(),
            Error::InvalidAccessCode
        );
    }

    let mut link = link().with_access_code("größe").unwrap();
    let token = LinkToken::parse(&link.full_token()).unwrap();
    assert!(link.access_code.as_ref().unwrap().starts_with("$2y$12$"));
    assert_eq!(
        link.check(&token, None, NOW),
        Err(Refused::AccessCodeRequired)
    );
    assert_eq!(
        link.check(&token, guess("grösse", 1), NOW),
        Err(Refused::WrongAccessCode)
    );
    assert_eq!(link.check(&token, guess("größe", 1), NOW), Ok(()));

    // Even the right code is refused after too many attempts.
    for (attempt, expected) in [
        (MAX_ATTEMPTS, Ok(())),
        (MAX_ATTEMPTS + 1, Err(Refused::TooManyAttempts)),
        (u32::MAX, Err(Refused::TooManyAttempts)),
    ] {
        assert_eq!(link.check(&token, guess("größe", attempt), NOW), expected);
    }
    // A wrong token never asks for a code, so it cannot use up attempts.
    let wrong = LinkToken::parse(&format!("{}:x", link.id)).unwrap();
    assert_eq!(link.check(&wrong, None, NOW), Err(Refused::WrongToken));

    for hash in [
        "",
        "größe",
        "$argon2id$v=19$m=65536,t=4,p=1$YQ$YQ",
        &"ü".repeat(30),
    ] {
        link.access_code = Some(hash.to_owned());
        let refused = link.check(&token, guess("größe", 1), NOW);
        assert_eq!(refused, Err(Refused::UnsupportedAccessCodeHash));
    }
}

#[test]
fn debug_output_holds_no_secrets() {
    let secret = "s3cret";
    let link = link().with_access_code(secret).unwrap();
    let file = File {
        path: secret.into(),
        headers: vec![(secret.into(), secret.into())],
        ..File::default()
    };
    let login = Login {
        user_id: UserId::Int(1),
        guard: None,
        remember: false,
        response: Response::redirect(secret),
    };
    let array = Value::Array(vec![(Key::Text(secret.into()), secret.into())]);
    let output = format!(
        "{:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
        AppKey::parse(secret).unwrap(),
        guess(secret, 1),
        link,
        LinkToken::parse(&link.full_token()).unwrap(),
        Envelope::open(&Envelope::seal("rust:x", secret, &key()), &key()).unwrap(),
        text(secret),
        Action::Login(login),
        Action::Download(file),
        Action::Custom(
            Object::new("A")
                .private("password", secret)
                .public("list", array)
        ),
    );

    for hidden in [
        secret,
        link.token.as_str(),
        link.action.as_str(),
        link.access_code.as_deref().unwrap(),
    ] {
        assert!(!output.contains(hidden), "{output}");
    }
}

#[test]
fn own_types_can_be_signed() {
    let sealed = Envelope::seal("rust:login", r#"{"user":1}"#, &key());
    let envelope = Envelope::open(&sealed, &key()).unwrap();

    assert_eq!(
        (envelope.kind(), envelope.value()),
        ("rust:login", r#"{"user":1}"#)
    );
    assert!(Action::open(&sealed, &key()).is_err());
}
