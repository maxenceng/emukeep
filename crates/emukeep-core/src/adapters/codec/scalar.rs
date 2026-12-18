//! How an intent [`Value`] is written as text and read back, for formats whose values are text.

use crate::intent::Value;

/// A value as a bare token: no quotes, no escapes.
pub(super) fn render(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Integer(i) => i.to_string(),
        Value::Float(f) => format!("{f:?}"),
        Value::Boolean(b) => b.to_string(),
    }
}

/// The value a bare token most plausibly is: a boolean, a number, else a string.
pub(in crate::adapters) fn infer(text: &str) -> Value {
    match text {
        "true" => return Value::Boolean(true),
        "false" => return Value::Boolean(false),
        _ => {}
    }
    if let Ok(i) = text.parse::<i64>()
        && i.to_string() == text
    {
        return Value::Integer(i);
    }
    let floaty = text.contains(['.', 'e', 'E'])
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'-' | b'+'));
    if floaty && let Ok(f) = text.parse::<f64>() {
        return Value::Float(f);
    }
    Value::String(text.to_owned())
}

/// Whether `text`, as a file holds it, already stands for `value`: `1` and `1.0` are the same
/// number, but only `true` and `false` are booleans.
pub(in crate::adapters) fn same_as_text(value: &Value, text: &str) -> bool {
    match value {
        Value::String(s) => s == text,
        Value::Boolean(b) => text == if *b { "true" } else { "false" },
        Value::Integer(i) => text.parse::<i64>() == Ok(*i) || text.parse::<f64>() == Ok(*i as f64),
        Value::Float(f) => text.parse::<f64>() == Ok(*f),
    }
}

/// Whether two values are equal, with `1` and `1.0` the same number.
pub(super) fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Integer(i), Value::Float(f)) | (Value::Float(f), Value::Integer(i)) => {
            (*i as f64) == *f
        }
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_read_back_as_the_value_they_were_written_from() {
        for value in [
            Value::Boolean(true),
            Value::Integer(-4),
            Value::Float(0.5),
            Value::Float(2.0),
            Value::String("Auto".into()),
        ] {
            assert_eq!(infer(&render(&value)), value);
        }
    }

    #[test]
    fn a_number_with_a_leading_zero_stays_text() {
        assert_eq!(infer("007"), Value::String("007".into()));
    }

    #[test]
    fn whole_floats_and_integers_are_the_same_number() {
        assert!(same_as_text(&Value::Integer(1), "1"));
        assert!(same_as_text(&Value::Float(1.0), "1"));
        assert!(same_as_text(&Value::Integer(1), "1.0"));
        assert!(!same_as_text(&Value::Integer(1), "1.5"));
        assert!(!same_as_text(&Value::Boolean(true), "1"));
    }
}
