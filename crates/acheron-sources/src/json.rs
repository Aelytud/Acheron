//! Tolerant access to upstream JSON: addons mix strings, numbers, arrays and null freely.

use serde_json::Value;

/// First non-empty string (or number) under one of the keys.
pub fn text(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| scalar(&value[*key]))
}

/// First non-empty list under one of the keys. A single string counts as a list of one.
pub fn texts(value: &Value, keys: &[&str]) -> Vec<String> {
    keys.iter()
        .map(|key| match &value[*key] {
            Value::Array(items) => items.iter().filter_map(scalar).collect(),
            other => scalar(other).into_iter().collect::<Vec<_>>(),
        })
        .find(|list| !list.is_empty())
        .unwrap_or_default()
}

/// First non-negative whole number under one of the keys, also when written as a string.
pub fn whole(value: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter().find_map(|key| match &value[*key] {
        Value::String(s) => s.trim().parse().ok(),
        other => other.as_u64(),
    })
}

pub fn items<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map_or(&[], Vec::as_slice)
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.trim()).filter(|s| !s.is_empty()).map(str::to_owned),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}
