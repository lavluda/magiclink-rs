//! Links that the PHP package 2.28 made. See `tests/php/generate.php`.

mod common;

use common::{KEY, NOW, php_link, php_row};
use magiclink::php::{Key, Object, Value};
use magiclink::{Action, AppKey, Error, File, LinkToken, Login, Refused, Response, UserId};
use serde_json::json;

fn key() -> AppKey {
    AppKey::parse(KEY).unwrap()
}

fn open(name: &str) -> Action {
    Action::open(&php_link(name).action, &key()).unwrap()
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
    assert_eq!(open("login"), Action::Login(login()));
    assert_eq!(open("login_full"), Action::Login(full_login()));
    assert_eq!(
        open("text"),
        Action::Respond(Response::Text("<p>Grüße, 世界 🎉</p>".into()))
    );
    assert_eq!(
        open("json"),
        Action::Respond(Response::Json(
            json!({"ok": true, "items": [1, "zwei", null], "url": "a/b"})
        ))
    );
    assert_eq!(open("download"), Action::Download(download()));
    assert_eq!(
        open("inline"),
        Action::Inline(File {
            path: "plain.txt".into(),
            ..File::default()
        })
    );

    let Action::Respond(Response::Object(response)) = open("response_object") else {
        panic!()
    };
    assert_eq!(response.class(), r"Illuminate\Http\Response");
    assert_eq!(response.text("content"), Some("teapot"));

    let closure = Action::open(&php_link("closure").action, &key());
    assert_eq!(closure.unwrap_err(), Error::Unsupported("a PHP closure"));
}

#[test]
fn custom_classes_open_with_all_visibilities() {
    let Action::Custom(object) = open("custom") else {
        panic!()
    };
    assert_eq!(object.class(), r"App\Actions\Invite");
    assert_eq!(
        object.text("magiclinkId"),
        Some(php_link("custom").id.as_str())
    );
    for name in ["note", "tags", "guest", "next"] {
        assert!(object.get(name) == custom().get(name), "{name}");
    }

    let Action::Custom(object) = open("login_subclass") else {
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

    let Action::Custom(view) = open("view") else {
        panic!()
    };
    assert_eq!(view.text("view"), Some("welcome"));
    let Action::Custom(controller) = open("controller") else {
        panic!()
    };
    assert_eq!(
        controller.text("controllerClass"),
        Some(r"App\Http\ReportController")
    );
}

/// The strongest check without PHP: Rust writes the same bytes. PHP adds the current date to a redirect, so those
/// are checked by PHP itself in `php_opens_rust.rs`.
#[test]
fn rust_writes_the_same_bytes_as_php() {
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
        let link = php_link(name);
        assert_eq!(
            action.seal(&link.id, &key()).unwrap(),
            link.action,
            "{name}"
        );
    }
}

#[test]
fn the_url_and_the_limits_are_the_same() {
    let link = php_link("login");
    let path = php_row("login")["path"].as_str().unwrap().to_owned();
    assert_eq!(
        link.url("https://app.test/magiclink/"),
        format!("https://app.test/magiclink/{path}")
    );

    let token = LinkToken::parse(&path).unwrap();
    assert_eq!(link.available_at, Some(NOW + 3600));
    assert_eq!(link.check(&token, None, NOW + 3600), Ok(()));
    assert_eq!(link.check(&token, None, NOW + 3601), Err(Refused::Expired));

    for name in ["forever", "lifetime_zero"] {
        let link = php_link(name);
        assert_eq!(
            link.check(
                &LinkToken::parse(&link.full_token()).unwrap(),
                None,
                i64::MAX
            ),
            Ok(())
        );
    }

    let used_up = php_link("used_up");
    let token = LinkToken::parse(&used_up.full_token()).unwrap();
    assert_eq!(used_up.check(&token, None, NOW), Err(Refused::UsedUp));
}

#[test]
fn an_access_code_of_php_works() {
    let link = php_link("access_code");
    let token = LinkToken::parse(&link.full_token()).unwrap();

    assert_eq!(
        link.check(&token, None, NOW),
        Err(Refused::AccessCodeRequired)
    );
    assert_eq!(
        link.check(&token, Some("password 1"), NOW),
        Err(Refused::WrongAccessCode)
    );
    assert_eq!(
        link.check(&token, Some(""), NOW),
        Err(Refused::WrongAccessCode)
    );
    assert_eq!(link.check(&token, Some("pässword 1"), NOW), Ok(()));
}
