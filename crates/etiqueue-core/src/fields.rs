//! Fill-in fields in label text, written `{name}`.

/// A field name, if `text` is one followed by `}`.
fn leading_field(text: &str) -> Option<&str> {
    let (name, _) = text.split_once('}')?;
    let named = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-');
    (!name.trim().is_empty() && name.chars().all(named)).then_some(name)
}

/// The fields of `text`, each once, in order of appearance.
pub fn fields(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for (at, _) in text.match_indices('{') {
        if let Some(name) = leading_field(&text[at + 1..])
            && !found.iter().any(|f| f == name)
        {
            found.push(name.to_string());
        }
    }
    found
}

/// Replaces each field that `value` knows. Others stay as written, and a
/// value that looks like a field is not filled again.
pub fn fill<'a>(text: &str, value: impl Fn(&str) -> Option<&'a str>) -> String {
    let mut filled = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('{') {
        filled.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        match leading_field(rest).and_then(|name| Some((name, value(name)?))) {
            Some((name, value)) => {
                filled.push_str(value);
                rest = &rest[name.len() + 1..];
            }
            None => filled.push('{'),
        }
    }
    filled.push_str(rest);
    filled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_and_fills_fields() {
        let text = "{room} {port}\n{port} {} { } {a.b} {{x}";
        assert_eq!(fields(text), ["room", "port", "x"]);
        let filled = fill(text, |name| match name {
            "room" => Some("{port}"),
            "port" => Some("7"),
            _ => None,
        });
        assert_eq!(filled, "{port} 7\n7 {} { } {a.b} {{x}");
    }
}
