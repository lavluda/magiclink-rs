use magiclink::Link;
use serde_json::Value;

pub const KEY: &str = "base64:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";
pub const NOW: i64 = 1_800_000_000;

/// The newest version of the PHP package that made fixtures.
pub const LATEST: &str = "2.29.1";

/// A link of `tests/php/generate.php`.
pub fn php_link(version: &str, name: &str) -> Link {
    let row = &php_row(version, name);
    let text = |field: &str| row[field].as_str().map(str::to_owned);
    let number = |field: &str| {
        row[field]
            .as_u64()
            .map(|number| u32::try_from(number).unwrap())
    };

    Link {
        id: text("id").unwrap(),
        token: text("token").unwrap(),
        action: text("action").unwrap(),
        num_visits: number("num_visits").unwrap(),
        max_visits: number("max_visits"),
        available_at: row["available_at"].as_i64(),
        access_code: text("access_code"),
    }
}

pub fn php_row(version: &str, name: &str) -> Value {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    let file = std::fs::read_to_string(format!("{folder}/php_links_{version}.json")).unwrap();
    let file: Value = serde_json::from_str(&file).unwrap();
    assert_eq!(
        (file["key"].as_str(), file["now"].as_i64()),
        (Some(KEY), Some(NOW))
    );

    file["links"][name].clone()
}
