use serde::de::IgnoredAny;

/// Aşırı iç içe bir gövdenin girintiyle şişmesine karşı sınır.
const MAX_OUTPUT: usize = 8 * 1024 * 1024;

/// JSON'u girintiler. Sayılar, kaçışlar ve anahtar sırası olduğu gibi kalır.
///
/// Geçersiz JSON veya aşırı büyüyen çıktı için `None` döner.
pub(crate) fn format(text: &str) -> Option<String> {
    serde_json::from_str::<IgnoredAny>(text).ok()?;
    let mut output = String::with_capacity(text.len() * 2);
    let mut depth = 0usize;
    let mut chars = text.chars().peekable();
    while let Some(current) = chars.next() {
        match current {
            '"' => {
                output.push('"');
                while let Some(inner) = chars.next() {
                    output.push(inner);
                    match inner {
                        '\\' => output.extend(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '{' | '[' => {
                output.push(current);
                while chars.next_if(|next| next.is_ascii_whitespace()).is_some() {}
                if let Some(close) = chars.next_if(|next| matches!(next, '}' | ']')) {
                    output.push(close);
                } else {
                    depth += 1;
                    new_line(&mut output, depth);
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                new_line(&mut output, depth);
                output.push(current);
            }
            ',' => {
                output.push(',');
                new_line(&mut output, depth);
            }
            ':' => output.push_str(": "),
            other if other.is_ascii_whitespace() => {}
            other => output.push(other),
        }
        if output.len() > MAX_OUTPUT {
            return None;
        }
    }
    Some(output)
}

fn new_line(output: &mut String, depth: usize) {
    output.push('\n');
    output.extend(std::iter::repeat_n("  ", depth));
}

#[cfg(test)]
mod tests {
    use super::format;

    #[test]
    fn indents_without_touching_values() {
        let input =
            r#"{"b":12345678901234567890.10,"a":[1,{"x":"a,\"{b}: ş\\"}], "e":{ }, "l":[]}"#;
        let expected = r#"{
  "b": 12345678901234567890.10,
  "a": [
    1,
    {
      "x": "a,\"{b}: ş\\"
    }
  ],
  "e": {},
  "l": []
}"#;
        assert_eq!(format(input).unwrap(), expected);
        assert_eq!(format(expected).unwrap(), expected);
    }

    #[test]
    fn rejects_invalid_and_exploding_input() {
        assert_eq!(format("{bozuk"), None);
        let nested = format!(
            "{}{}{}",
            "[".repeat(120),
            "1,".repeat(60_000) + "1",
            "]".repeat(120)
        );
        assert_eq!(format(&nested), None);
    }
}
