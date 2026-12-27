# magiclink-rs

[![CI](https://github.com/lavluda/magiclink-rs/actions/workflows/test.yml/badge.svg?branch=main)](https://github.com/lavluda/magiclink-rs/actions/workflows/test.yml)
[![Version](https://img.shields.io/github/v/tag/lavluda/magiclink-rs?label=version&sort=semver)](https://github.com/lavluda/magiclink-rs/tags)
[![Rust version](https://img.shields.io/badge/rust-1.88%2B-orange)](https://github.com/lavluda/magiclink-rs/blob/main/Cargo.toml)
[![License](https://img.shields.io/github/license/lavluda/magiclink-rs)](https://github.com/lavluda/magiclink-rs/blob/main/LICENSE)
[![Dependencies](https://deps.rs/repo/github/lavluda/magiclink-rs/status.svg)](https://deps.rs/repo/github/lavluda/magiclink-rs)
[![Open issues](https://img.shields.io/github/issues/lavluda/magiclink-rs)](https://github.com/lavluda/magiclink-rs/issues)

**Magic links for Rust: signed, expiring URLs that log a user in or do another action.**

[Install](#install) · [Quick start](#quick-start) · [Security](#security) · [PHP compatibility](#php-compatibility) · [Tests](#tests) · [License](#license)

A link has a random token, an optional time limit, an optional number of visits and an
optional access code. Its action is signed with HMAC-SHA256. The crate has no database
driver, no web framework and no clock: you store a `Link`, and you pass the time.

## Install

```toml
[dependencies]
magiclink-rs = { git = "https://github.com/lavluda/magiclink-rs", tag = "v0.2.0" }
```

Requires Rust 1.88 or later.

## Quick start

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

### Count each visit

`Link::check` does not use up a visit. Count it in one statement, and run the action only
when the statement changed a row. If you read, compare and write in separate steps, two
requests at the same time can both use a one-time link:

```sql
UPDATE magic_links SET num_visits = num_visits + 1
WHERE id = ? AND (max_visits IS NULL OR num_visits < max_visits)
```

In MySQL, `num_visits` holds at most 255. For a link without a limit, visit 256 makes this
statement fail. Ignore that error for such a link, as PHP does.

### Limit the access code

`Link::with_access_code` protects a link with a code. Who has the URL can try codes until one
fits, so the attempts for each link must have a limit. The crate stores nothing: you count,
and `Link::check` refuses more than 5 attempts (`MAX_ATTEMPTS`) without comparing the code.

1. Call `check` without a guess. Go on only after `AccessCodeRequired`.
2. Add 1 to the attempts of this link, in one statement and before the comparison.
3. Call `check` with the code and that number.
4. After `Ok`, delete the count. After `TooManyAttempts`, answer with status 429.

```rust
use magiclink::{Guess, Link, LinkToken, Refused};

fn enter(link: &Link, token: &LinkToken, code: Option<&str>, now: i64) -> Result<(), Refused> {
    match (link.check(token, None, now), code) {
        (Err(Refused::AccessCodeRequired), Some(code)) => {
            let attempt = count_attempt(&link.id, now);
            link.check(token, Some(Guess { code, attempt }), now)
        }
        (result, _) => result,
    }
}

fn count_attempt(link_id: &str, now: i64) -> u32 {
    todo!("run the SQL below")
}
```

`count_attempt` with a window of 300 seconds, for PostgreSQL and SQLite. In MySQL, use
`ON DUPLICATE KEY UPDATE`, then `SELECT` the number in the same transaction:

```sql
CREATE TABLE magic_link_attempts (
    link_id CHAR(36) PRIMARY KEY, attempts INTEGER NOT NULL, ends_at BIGINT NOT NULL
);

INSERT INTO magic_link_attempts AS old (link_id, attempts, ends_at)
VALUES (:id, 1, :now + 300)
ON CONFLICT (link_id) DO UPDATE SET
    attempts = CASE WHEN old.ends_at <= :now THEN 1 ELSE old.attempts + 1 END,
    ends_at = CASE WHEN old.ends_at <= :now THEN :now + 300 ELSE old.ends_at END
RETURNING attempts
```

Count per link, not per IP address: an attacker can change the address. Use long random
codes, and take the code from the body of a `POST`, so that it is not in logs.

### Sign your own text

For an action that only Rust must read, sign your own text with `Envelope::seal` and
read it with `Envelope::open`.

## Security

- Nothing is parsed before its signature is good. Unsigned actions are refused.
- One-time links and access codes are safe only when you count as shown above.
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
and a Rust program can use the same `magic_links` table and `APP_KEY`. Each one opens the
links of the other. The tests check this in both directions with the real package, versions
**2.28.0** and **2.29.1**. The format of links and signatures is the same in both.

Use 2.29.1 or later in PHP. Older versions have
[known security faults](https://github.com/cesargb/laravel-magiclink/security/advisories):
one-time links that work twice, no limit for access codes, and a migration command that
builds unsafe objects.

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
- Access codes must be bcrypt, the Laravel default. A code that not every PHP version
  accepts (`""`, `"0"`, or with a `|`) is an error, and so is one longer than 72 bytes.
- PHP counts the attempts for an access code in its cache. The two programs do not share this
  count, so a visitor has 5 attempts in each.

Not supported:

- Closures, PHP references, enums and `Serializable` objects in an action
- Floats in exponent form, such as `1.0E+25`
- Private properties of a parent class
- The cookie that remembers an access code, the routes, the events and the rate limit
- Unsigned actions of version 2.24.1 and older

Nobody can prove where an unsigned action comes from. Do not sign or convert old links, and
do not run `php artisan magiclink:migrate` of older versions. Delete the old links and make
new ones:

```sql
DELETE FROM magic_links WHERE action LIKE 'O:%' OR action LIKE 'Tzo%'
```

This is not an official project of the PHP package. It is a port of it, under the same
MIT license. There is also a [Go version](https://github.com/lavluda/magiclink).

## Tests

`cargo test` uses links that PHP made. To let PHP open links that Rust makes, use the
autoload file of any Laravel project that has the package:

```sh
export MAGICLINK_AUTOLOAD=/path/to/vendor/autoload.php
cargo test -- --ignored
php tests/php/generate.php > tests/fixtures/php_links_<version>.json
```

## Contributing

Bug reports and pull requests are welcome. For a large change, please
[open an issue](https://github.com/lavluda/magiclink-rs/issues) first. Run `cargo test` before you send a pull request.

## License

[MIT](https://github.com/lavluda/magiclink-rs/blob/main/LICENSE)
