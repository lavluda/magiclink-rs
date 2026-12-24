//! The PHP package opens links that Rust makes. Needs PHP: see "Tests" in the README.

#[expect(dead_code, reason = "each test file uses a part")]
mod common;

use std::io::Write;
use std::process::{Command, Stdio};

use common::{KEY, NOW};
use magiclink::php::{Key, Object, Value};
use magiclink::{Action, AppKey, File, Link, Login, Response, UserId};
use serde_json::{Map, Value as Json, json};

const TEXT: &str = "Grüße, 世界 🎉 \"quoted\" / \\ ; } {";

fn row(link: &Link) -> Json {
    json!({
        "id": link.id, "token": link.token, "action": link.action, "num_visits": link.num_visits,
        "max_visits": link.max_visits, "available_at": link.available_at, "access_code": link.access_code,
    })
}

fn run_php(links: Map<String, Json>) -> Json {
    let mut php = Command::new("php")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/php/check.php"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let input = json!({"now": NOW, "links": links}).to_string();
    php.stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = php.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );

    serde_json::from_slice(&output.stdout).unwrap()
}

fn login(response: Response) -> Login {
    Login {
        user_id: UserId::Text("0190-äö".into()),
        guard: Some("admin".into()),
        remember: true,
        response,
    }
}

fn invite() -> Object {
    let guest = Object::new(r"App\Data\Guest")
        .public("email", "guest@app.test")
        .public("name", TEXT)
        .protected("account", 8)
        .private("newsletter", false);

    // The property `tags` is not set, so PHP keeps its default.
    Object::new(r"App\Actions\Invite")
        .public("note", TEXT)
        .private("guest", guest)
        .private("next", "/next")
}

#[test]
#[ignore = "needs PHP and MAGICLINK_AUTOLOAD"]
fn php_runs_the_actions() {
    let key = AppKey::parse(KEY).unwrap();
    let url = "https://app.test/a?b=1&c='x'\"<ü>";
    let file = File {
        path: "größe.txt".into(),
        name: Some("report.txt".into()),
        headers: vec![("X-Test".into(), "yes".into())],
        disk: Some("files".into()),
    };
    let subclass = login(Response::Text("in".into()))
        .to_object(r"App\Actions\WelcomeLogin", &key)
        .unwrap();
    let data = Value::Array(vec![(Key::Text("name".into()), "Zoë".into())]);
    let view = Object::new(r"MagicLink\Actions\ViewAction")
        .protected("view", "welcome")
        .protected("data", data)
        .protected("mergeData", Value::Array(vec![]));

    let mut links = Map::new();
    let mut ids = Map::new();
    for (name, action) in [
        (
            "login",
            Action::Login(login(Response::Redirect {
                url: url.into(),
                status: 303,
            })),
        ),
        ("subclass", Action::Custom(subclass)),
        (
            "permanent",
            Action::Respond(Response::Redirect {
                url: "/home".into(),
                status: 301,
            }),
        ),
        ("text", Action::Respond(Response::Text(TEXT.into()))),
        (
            "json",
            Action::Respond(Response::Json(json!({"a": [1, null, TEXT]}))),
        ),
        ("download", Action::Download(file.clone())),
        ("inline", Action::Inline(file)),
        ("view", Action::Custom(view)),
        ("custom", Action::Custom(invite())),
    ] {
        let link = Link::new(&action, &key, Some(NOW), Some(1)).unwrap();
        ids.insert(name.into(), link.id.clone().into());
        links.insert(name.into(), row(&link));
    }
    let seen = run_php(links);
    let result = |name: &str| &seen[name]["result"];

    assert_eq!(seen["login"]["logins"], json!([["admin", "0190-äö", true]]));
    assert_eq!(
        result("login")["class"],
        r"Illuminate\Http\RedirectResponse"
    );
    assert_eq!(
        (&result("login")["status"], &result("login")["location"]),
        (&json!(303), &json!(url))
    );
    assert_eq!(
        seen["subclass"],
        json!({"result": "in", "logins": [["admin", "0190-äö", true]]})
    );
    assert_eq!(
        (
            &result("permanent")["status"],
            &result("permanent")["location"]
        ),
        (&json!(301), &json!("/home"))
    );
    assert_eq!(result("text"), TEXT);
    assert_eq!(*result("json"), json!({"a": [1, null, TEXT]}));
    for (name, disposition) in [("download", "attachment"), ("inline", "inline")] {
        let file = result(name);
        assert_eq!(
            (&file["text"], &file["test"]),
            (&json!("file content"), &json!("yes")),
            "{name}"
        );
        assert_eq!(
            file["disposition"],
            format!("{disposition}; filename=report.txt")
        );
    }
    assert_eq!(result("view"), "Hello Zoë");

    let custom = result("custom");
    assert_eq!(
        (&custom["note"], &custom["next"]),
        (&json!(TEXT), &json!("/next"))
    );
    assert_eq!(
        (&custom["tags"]["key"], &custom["link"]),
        (&json!(1.5), &ids["custom"])
    );
    let guest = custom["guest"].as_str().unwrap();
    for part in [
        "[email] => guest@app.test",
        TEXT,
        "[account:protected] => 8",
        "[newsletter:App\\Data\\Guest:private]",
    ] {
        assert!(guest.contains(part), "{guest}");
    }
}

#[test]
#[ignore = "needs PHP and MAGICLINK_AUTOLOAD"]
fn php_applies_the_limits() {
    let key = AppKey::parse(KEY).unwrap();
    let make = |key: &AppKey, available_at, max_visits| {
        Link::new(
            &Action::Respond(Response::Text("x y".into())),
            key,
            available_at,
            max_visits,
        )
        .unwrap()
    };
    let coded = |code: &str| {
        let mut row = row(&make(&key, None, None).with_access_code("größe").unwrap());
        row["try_code"] = code.into();
        row
    };
    let mut changed = make(&key, None, None);
    changed.action = changed.action.replacen("x y", "x z", 1);

    let seen = run_php(Map::from_iter([
        ("forever".into(), row(&make(&key, None, None))),
        ("expired".into(), row(&make(&key, Some(NOW - 1), None))),
        ("used_up".into(), row(&make(&key, None, Some(0)))),
        ("right_code".into(), coded("größe")),
        ("wrong_code".into(), coded("grösse")),
        ("changed".into(), row(&changed)),
        (
            "other_key".into(),
            row(&make(&AppKey::parse("another key").unwrap(), None, None)),
        ),
    ]));

    assert_eq!(seen["forever"]["result"], "x y");
    assert_eq!(
        (&seen["expired"], &seen["used_up"]),
        (&json!("not valid"), &json!("not valid"))
    );
    assert_eq!(
        (&seen["right_code"], &seen["wrong_code"]),
        (&json!(true), &json!(false))
    );
    for name in ["changed", "other_key"] {
        assert!(
            seen[name]
                .as_str()
                .unwrap()
                .starts_with("HMAC validation failed"),
            "{}",
            seen[name]
        );
    }
}
