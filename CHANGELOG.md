# Changelog

## 0.2.2

The crate is now named `magiclink`. It was `magiclink-rs` on crates.io. The code did not change.

## 0.2.1

### Fixed

- `AppKey::parse` accepts a base64 key with bits after the last byte, as PHP does.
- The README says what happens at visit 256 of a link without a limit in MySQL.

## 0.2.0

A security release. It follows the
[advisories](https://github.com/cesargb/laravel-magiclink/security/advisories) of the PHP
package up to version 2.29.1. The format of links did not change: stored links stay valid.

### Security

- `Link::check` refuses more than 5 attempts for an access code (`Refused::TooManyAttempts`). In
  0.1 only a comment asked for a limit (as GHSA-xc4p-3vgh-p5pf).
- The README of 0.1 told you to run `php artisan magiclink:migrate` for old unsigned links. Do
  not run it: it can build unsafe objects, and it signs links of unknown origin
  (GHSA-7qf4-mg4m-26fp). Delete those links and make new ones.
- The documentation of `Link::check` now says that you must count a visit in one conditional
  `UPDATE` (as GHSA-4426-mcrr-gf94).

### Changes for programs that use 0.1

- The second argument of `Link::check` is `Option<Guess>`, not `Option<&str>`. Count the attempt
  first, then write `Some(Guess { code, attempt })`. See "Limit the access code" in the README.
- `LinkToken::parse` gives `None` when the id is not a UUID. PostgreSQL gave an error for the query.

### Fixed

- Unsigned links come from version 2.24.1 of the PHP package and older, not 2.24.2.

## 0.1.0

The first version.
