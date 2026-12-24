//! Links that versions 2.28.0 and 2.29.1 of the PHP package made. See `tests/php/generate.php`.

mod common;

use common::{KEY, LATEST, NOW, php_link, php_row};
use magiclink::php::{Key, Object, Value};
use magiclink::{Action, AppKey, Error, File, Guess, LinkToken, Login, Refused, Response, UserId};
use serde_json::json;

const VERSIONS: [&str; 2] = ["2.28.0", LATEST];

fn key() -> AppKey {
    AppKey::parse(KEY).unwrap()
}

fn open(version: &str, name: &str) -> Action {
    Action::open(&php_link(version, name).action, &key()).unwrap()
}

fn guess(code: &str) -> Option<Guess<'_>> {
    Some(Guess { code, attempt: 1 })
}

fn login() -> Login {
    Login {
        user_id: UserId::Int(42),
        guard: None,
        remember: false,
        response: Response::redirect("/"),
    }
}

fn full_login() -> Login {
    Login {
        user_id: UserId::Text("0190-äö".into()),
        guard: Some("admin".into()),
        remember: true,
        response: Response::Redirect {
            url: "https://app.test/a?b=1&c='x'\"<ü>".into(),
            status: 303,
        },
    }
}

fn download() -> File {
    File {
        path: "reports/größe.txt".into(),
        name: Some("report.txt".into()),
        headers: vec![("X-Test".into(), "yes".into())],
        disk: Some("files".into()),
    }
}

fn custom() -> Object {
    let nested = vec![
        (Key::Int(0), false.into()),
        (Key::Int(1), Value::Null),
        (Key::Int(2), (-3).into()),
    ];
    let tags = vec![
        (Key::Int(0), "a".into()),
        (Key::Text("key".into()), 1.5.into()),
        (Key::Int(9), Value::Array(nested)),
    ];
    let guest = Object::new(r"App\Data\Guest")
        .public("email", "guest@app.test")
        .public("name", Value::Null)
        .protected("account", 7)
        .private("newsletter", true);

    Object::new(r"App\Actions\Invite")
        .public("note", "Grüße, 世界 🎉 \"quoted\" / \\ ; } {")
        .protected("tags", Value::Array(tags))
        .private("guest", guest)
        .private("next", "https://app.test/next")
}

#[test]
fn package_actions_open() {
    for version in VERSIONS {
        assert_eq!(open(version, "login"), Action::Login(login()));
        assert_eq!(open(version, "login_full"), Action::Login(full_login()));
        assert_eq!(
            open(version, "text"),
            Action::Respond(Response::Text("<p>Grüße, 世界 🎉</p>".into()))
        );
        assert_eq!(
            open(version, "json"),
            Action::Respond(Response::Json(
                json!({"ok": true, "items": [1, "zwei", null], "url": "a/b"})
            ))
        );
        assert_eq!(open(version, "download"), Action::Download(download()));
        assert_eq!(
            open(version, "inline"),
            Action::Inline(File {
                path: "plain.txt".into(),
                ..File::default()
            })
        );

        let Action::Respond(Response::Object(response)) = open(version, "response_object") else {
            panic!()
        };
        assert_eq!(response.class(), r"Illuminate\Http\Response");
        assert_eq!(response.text("content"), Some("teapot"));

        let closure = Action::open(&php_link(version, "closure").action, &key());
        assert_eq!(closure.unwrap_err(), Error::Unsupported("a PHP closure"));
    }
}

#[test]
fn custom_classes_open_with_all_visibilities() {
    for version in VERSIONS {
        let Action::Custom(object) = open(version, "custom") else {
            panic!()
        };
        assert_eq!(object.class(), r"App\Actions\Invite");
        assert_eq!(
            object.text("magiclinkId"),
            Some(php_link(version, "custom").id.as_str())
        );
        for name in ["note", "tags", "guest", "next"] {
            assert!(object.get(name) == custom().get(name), "{name}");
        }

        let Action::Custom(object) = open(version, "login_subclass") else {
            panic!()
        };
        let login = Login::from_object(&object, &key()).unwrap();
        assert_eq!(
            (login.user_id, login.guard.as_deref()),
            (UserId::Int(42), Some("web"))
        );
        assert_eq!(
            login.response,
            Response::Redirect {
                url: "/home".into(),
                status: 301
            }
        );

        let Action::Custom(view) = open(version, "view") else {
            panic!()
        };
        assert_eq!(view.text("view"), Some("welcome"));
        let Action::Custom(controller) = open(version, "controller") else {
            panic!()
        };
        assert_eq!(
            controller.text("controllerClass"),
            Some(r"App\Http\ReportController")
        );
    }
}

/// The strongest check without PHP: Rust writes the same bytes. PHP adds the current date to a redirect, so those
/// are checked by PHP itself in `php_opens_rust.rs`.
#[test]
fn rust_writes_the_same_bytes_as_php() {
    for version in VERSIONS {
        let json = json!({"items": [1, "zwei", null], "ok": true, "url": "a/b"});
        for (name, action) in [
            (
                "text",
                Action::Respond(Response::Text("<p>Grüße, 世界 🎉</p>".into())),
            ),
            ("json", Action::Respond(Response::Json(json))),
            ("download", Action::Download(download())),
            ("custom", Action::Custom(custom())),
        ] {
            let link = php_link(version, name);
            assert_eq!(
                action.seal(&link.id, &key()).unwrap(),
                link.action,
                "{name}"
            );
        }
    }
}

#[test]
fn the_url_and_the_limits_are_the_same() {
    for version in VERSIONS {
        let link = php_link(version, "login");
        let path = php_row(version, "login")["path"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(
            link.url("https://app.test/magiclink/"),
            format!("https://app.test/magiclink/{path}")
        );

        let token = LinkToken::parse(&path).unwrap();
        assert_eq!(link.available_at, Some(NOW + 3600));
        assert_eq!(link.check(&token, None, NOW + 3600), Ok(()));
        assert_eq!(link.check(&token, None, NOW + 3601), Err(Refused::Expired));

        for name in ["forever", "lifetime_zero"] {
            let link = php_link(version, name);
            assert_eq!(
                link.check(
                    &LinkToken::parse(&link.full_token()).unwrap(),
                    None,
                    i64::MAX
                ),
                Ok(())
            );
        }

        let used_up = php_link(version, "used_up");
        let token = LinkToken::parse(&used_up.full_token()).unwrap();
        assert_eq!(used_up.check(&token, None, NOW), Err(Refused::UsedUp));
    }
}

#[test]
fn an_access_code_of_php_works() {
    for version in VERSIONS {
        let link = php_link(version, "access_code");
        let token = LinkToken::parse(&link.full_token()).unwrap();

        assert_eq!(
            link.check(&token, None, NOW),
            Err(Refused::AccessCodeRequired)
        );
        assert_eq!(
            link.check(&token, guess("password 1"), NOW),
            Err(Refused::WrongAccessCode)
        );
        assert_eq!(
            link.check(&token, guess(""), NOW),
            Err(Refused::WrongAccessCode)
        );
        assert_eq!(link.check(&token, guess("pässword 1"), NOW), Ok(()));
    }
}
