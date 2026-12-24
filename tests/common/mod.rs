use magiclink::Link;
use serde_json::Value;

pub const KEY: &str = "base64:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";
pub const NOW: i64 = 1_800_000_000;

/// A link of `tests/php/generate.php`.
pub fn php_link(name: &str) -> Link {
    let row = &php_row(name);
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

pub fn php_row(name: &str) -> Value {
    let file: Value = serde_json::from_str(include_str!("../fixtures/php_links.json")).unwrap();
    assert_eq!(
        (file["key"].as_str(), file["now"].as_i64()),
        (Some(KEY), Some(NOW))
    );

    file["links"][name].clone()
}
