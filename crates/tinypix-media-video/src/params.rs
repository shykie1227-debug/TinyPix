//! Invariant-culture parameter parsing matching C# `CultureInfo.InvariantCulture`.

use serde_json::Value;

/// String form of a JSON scalar, equivalent to C# `TryGetValue(key, out string)`.
pub fn scalar(params: &Value, key: &str) -> Option<String> {
    match params.get(key)? {
        Value::String(value) => Some(value.clone()),
        Value::Number(value) => Some(value.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

pub fn parse_f64(params: &Value, key: &str, fallback: f64) -> f64 {
    scalar(params, key)
        .and_then(|raw| raw.trim().parse::<f64>().ok())
        .unwrap_or(fallback)
}

pub fn parse_i32(params: &Value, key: &str, fallback: i32) -> i32 {
    scalar(params, key)
        .and_then(|raw| raw.trim().parse::<i32>().ok())
        .unwrap_or(fallback)
}

pub fn flag(params: &Value, key: &str) -> bool {
    scalar(params, key).as_deref() == Some("1")
}

pub fn clamp_f64(value: f64, min: f64, max: f64) -> f64 {
    value.clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_string_and_numeric_json_scalars() {
        let p = serde_json::json!({"speed": "1.5", "volume": 125, "flipH": "1"});
        assert_eq!(parse_f64(&p, "speed", 1.0), 1.5);
        assert_eq!(parse_i32(&p, "volume", 100), 125);
        assert!(flag(&p, "flipH"));
        assert_eq!(parse_f64(&p, "missing", 2.5), 2.5);
        assert!(scalar(&p, "missing").is_none());
    }
}
