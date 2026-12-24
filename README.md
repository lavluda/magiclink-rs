# magiclink-rs

[![CI](https://github.com/lavluda/magiclink-rs/actions/workflows/test.yml/badge.svg?branch=main)](https://github.com/lavluda/magiclink-rs/actions/workflows/test.yml)
[![Version](https://img.shields.io/github/v/tag/lavluda/magiclink-rs?label=version&sort=semver)](https://github.com/lavluda/magiclink-rs/tags)
[![Rust version](https://img.shields.io/badge/rust-1.88%2B-orange)](https://github.com/lavluda/magiclink-rs/blob/main/Cargo.toml)
[![License](https://img.shields.io/github/license/lavluda/magiclink-rs)](https://github.com/lavluda/magiclink-rs/blob/main/LICENSE)
[![Dependencies](https://deps.rs/repo/github/lavluda/magiclink-rs/status.svg)](https://deps.rs/repo/github/lavluda/magiclink-rs)
[![Open issues](https://img.shields.io/github/issues/lavluda/magiclink-rs)](https://github.com/lavluda/magiclink-rs/issues)

Magic links for Rust: signed, expiring URLs that log a user in or do another action.

A link has a random token, an optional time limit, an optional number of visits and an
optional access code. Its action is signed with HMAC-SHA256. The crate has no database
driver, no web framework and no clock: you store a `Link`, and you pass the time.

```toml
[dependencies]
magiclink-rs = { git = "https://github.com/lavluda/magiclink-rs", tag = "v0.1.0" }
```

```rust
use magiclink::{Action, AppKey, Link, LinkToken, Login, Response, UserId};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let key = AppKey::parse("base64:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=")?;
    let now = 1_800_000_000; // Unix time

    // Make a link that is valid for one hour and one visit, then store it.
    let action = Action::Login(Login {
        user_id: UserId::Int(42),
        guard: None,
        remember: false,
        response: Response::redirect("/home"),
    });
    let link = Link::new(&action, &key, Some(now + 3600), Some(1))?;
    let url = link.url("https://app.test/magiclink");

    // A visitor opens the URL. Load the row with the id, check it, count the visit, do the action.
    let token = LinkToken::parse(url.rsplit('/').next().unwrap_or_default()).ok_or("no token")?;
    assert_eq!(token.id(), link.id);
    link.check(&token, None, now)?;
    if let Action::Login(login) = Action::open(&link.action, &key)? {
        assert_eq!(login.user_id, UserId::Int(42));
    }
    Ok(())
}
```

`Link::with_access_code` protects a link with a code. `Link::check` then gives
`AccessCodeRequired` until the visitor sends the right one.

Count a visit in one statement, so that two requests at the same time cannot both use
the last visit. Run the action only when it changed a row:

```sql
UPDATE magic_links SET num_visits = num_visits + 1
WHERE id = ? AND (max_visits IS NULL OR num_visits < max_visits)
```

For an action that only Rust must read, sign your own text with `Envelope::seal` and
read it with `Envelope::open`.

## Security

- Nothing is parsed before its signature is good. Unsigned actions are refused.
- A missing or empty key, or a key with bad base64, is an error.
- Tokens come from the random source of the operating system. Signatures, tokens and
  access codes are compared in constant time.
- `Debug` output and errors hold no key, token, access code or action content.
- The token is stored as plain text, as the PHP package does. Who can read the table can
  use the links.
- The signature covers the value and then the type, without a separator. This is the PHP
  format. Do not let a visitor choose the whole text of a `Response::Text`.

This crate has had no security audit.

## PHP compatibility

A Laravel app with [cesargb/laravel-magiclink](https://github.com/cesargb/laravel-magiclink)
2.28 and a Rust program can use the same `magic_links` table and `APP_KEY`. Each one opens
the links of the other. The tests check this with the real package in both directions.

| PHP | Rust |
| --- | --- |
| `LoginAction` | `Action::Login` |
| `ResponseAction` | `Action::Respond` with a redirect, text, JSON or a response object |
| `DownloadFileAction`, `InlineFileAction` | `Action::Download`, `Action::Inline` |
| `ViewAction`, `ControllerAction`, your own classes | `Action::Custom` with a `php::Object` |

Name the class and its properties for your own action. Visibility must be the same as in PHP:

```rust
use magiclink::{Action, php::Object};

let guest = Object::new(r"App\Data\Guest").public("email", "guest@app.test");
let action = Action::Custom(Object::new(r"App\Actions\Invite").private("guest", guest));
```

PHP opens a class inside an action only when `magiclink.allowed_classes` has it. For a PHP
class that extends `LoginAction`, use `Login::to_object` and `Login::from_object`.

Laravel stores `available_at` in the time zone of the app. Convert it to Unix time.

Differences:

- The time limit is a point in time, not a number of minutes. In PHP, 0 minutes is no limit.
- The token must match exactly. In PHP, the collation of the database can ignore case.
- Access codes must be bcrypt, the Laravel default. A code that PHP can never accept (`""`,
  `"0"`, or with a `|`) is an error, and so is one longer than 72 bytes.

Not supported:

- Closures, PHP references, enums and `Serializable` objects in an action
- Floats in exponent form, such as `1.0E+25`
- Private properties of a parent class
- Unsigned actions of version 2.24.2 and older: run `php artisan magiclink:migrate`
- The cookie that remembers an access code, the routes, the events and the rate limit

This is not an official project of the PHP package. It is a port of it, under the same
MIT license.

## Tests

`cargo test` uses links that PHP made. To let PHP open links that Rust makes, use the
autoload file of any Laravel project that has the package:

```sh
export MAGICLINK_AUTOLOAD=/path/to/vendor/autoload.php
cargo test -- --ignored
php tests/php/generate.php > tests/fixtures/php_links.json
```
