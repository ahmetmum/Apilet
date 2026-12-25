//! İstekteki `{{degisken}}` başvurularını değerleriyle değiştirir.

use std::collections::HashMap;

use crate::request::{Auth, Body, Field, PartValue, Proxy, RequestSpec};
use crate::variables::{ResolveError, VariableSet, parse_reference};

/// Gönderilecek bütün alanları çözer. Kapalı satırlar gönderilmediği için atlanır.
pub fn resolve_spec(
    mut spec: RequestSpec,
    variables: &VariableSet,
) -> Result<RequestSpec, ResolveError> {
    let mut fields = text_fields(&mut spec, false);
    let resolved = variables.resolve_all(fields.iter().map(|field| field.as_str()))?;
    for (field, value) in fields.iter_mut().zip(resolved) {
        **field = value;
    }
    drop(fields);
    Ok(spec)
}

/// Metindeki `{{ad}}` başvurularının adları.
pub(crate) fn references(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    replace_references(text, |name| {
        names.push(name.to_owned());
        None
    });
    names
}

/// Kapalı satırlar dahil, istekteki bütün başvuruların adları.
pub(crate) fn spec_references(spec: &mut RequestSpec) -> Vec<String> {
    let fields = text_fields(spec, true).into_iter();
    fields.flat_map(|field| references(field)).collect()
}

pub(crate) fn rename_references(text: &str, names: &HashMap<String, String>) -> String {
    replace_references(text, |name| {
        names.get(name).map(|name| format!("{{{{{name}}}}}"))
    })
}

/// Kapalı satırlar dahil, istekteki bütün başvuruları yeniden adlandırır.
pub(crate) fn rename_spec_references(spec: &mut RequestSpec, names: &HashMap<String, String>) {
    for field in text_fields(spec, true) {
        *field = rename_references(field, names);
    }
}

fn replace_references(text: &str, mut replace: impl FnMut(&str) -> Option<String>) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        output.push_str(&rest[..start]);
        rest = &rest[start..];
        // Başvuru değilse tek karakter ilerlenir; `{{{ad}}}` böylece tanınır.
        let after = parse_reference(rest).map_or(&rest[1..], |(name, after)| {
            if let Some(new) = replace(name) {
                output.push_str(&new);
                rest = after;
            }
            after
        });
        output.push_str(&rest[..rest.len() - after.len()]);
        rest = after;
    }
    output + rest
}

/// `{{ad}}` başvurusu taşıyabilen alanlar; `disabled` kapalı satırları da katar.
pub(crate) fn text_fields(spec: &mut RequestSpec, disabled: bool) -> Vec<&mut String> {
    let mut fields = vec![&mut spec.url];
    fields.extend(rows(&mut spec.params, disabled));
    fields.extend(rows(&mut spec.headers, disabled));
    match &mut spec.body {
        Body::None => {}
        Body::Json { text } | Body::Text { text } => fields.push(text),
        Body::Form { fields: form } => fields.extend(rows(form, disabled)),
        Body::Multipart { parts } => {
            for part in parts.iter_mut().filter(|part| part.enabled || disabled) {
                fields.push(&mut part.key);
                fields.push(match &mut part.value {
                    PartValue::Text { text } => text,
                    PartValue::File { path } => path,
                });
            }
        }
    }
    match &mut spec.auth {
        Auth::None => {}
        Auth::Basic { username, password } => fields.extend([username, password]),
        Auth::Bearer { token } => fields.push(token),
        Auth::ApiKey { name, value, .. } => fields.extend([name, value]),
        Auth::Kerberos { spn, .. } => fields.extend(spn),
    }
    if let Proxy::Custom { url } = &mut spec.options.proxy {
        fields.push(url);
    }
    fields.extend(&mut spec.options.extra_ca_path);
    fields
}

fn rows(fields: &mut [Field], disabled: bool) -> impl Iterator<Item = &mut String> {
    fields
        .iter_mut()
        .filter(move |field| field.enabled || disabled)
        .flat_map(|field| [&mut field.key, &mut field.value])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::{MultipartPart, RequestOptions};
    use crate::variables::{Layer, Variable};

    fn field(enabled: bool, key: &str, value: &str) -> Field {
        Field {
            enabled,
            key: key.into(),
            value: value.into(),
        }
    }

    fn spec(auth: Auth, body: Body) -> RequestSpec {
        RequestSpec {
            method: "GET".into(),
            url: "{{x}}".into(),
            params: vec![field(true, "{{x}}", "{{x}}")],
            headers: vec![field(true, "{{x}}", "{{x}}")],
            body,
            auth,
            options: RequestOptions {
                timeout_ms: 0,
                follow_redirects: true,
                max_redirects: 1,
                proxy: Proxy::Custom {
                    url: "{{x}}".into(),
                },
                extra_ca_path: Some("{{x}}".into()),
                verify_tls: true,
            },
        }
    }

    fn set(pairs: &[(&str, &str)]) -> VariableSet {
        VariableSet::new(pairs.iter().map(|(key, value)| Variable {
            layer: Layer::Global,
            key: (*key).into(),
            value: Some((*value).into()),
            secret: false,
            enabled: true,
        }))
    }

    #[test]
    fn every_field_of_every_kind_is_resolved() {
        let x = || "{{x}}".to_owned();
        let part = |value| MultipartPart {
            enabled: true,
            key: x(),
            value,
        };
        let cases = [
            (
                Auth::Basic {
                    username: x(),
                    password: x(),
                },
                Body::Json { text: x() },
            ),
            (Auth::Bearer { token: x() }, Body::Text { text: x() }),
            (
                Auth::ApiKey {
                    name: x(),
                    value: x(),
                    placement: crate::request::ApiKeyPlacement::Header,
                },
                Body::Form {
                    fields: vec![field(true, "{{x}}", "{{x}}")],
                },
            ),
            (
                Auth::Kerberos {
                    spn: Some(x()),
                    delegate: false,
                },
                Body::Multipart {
                    parts: vec![
                        part(PartValue::Text { text: x() }),
                        part(PartValue::File { path: x() }),
                    ],
                },
            ),
        ];
        for (auth, body) in cases {
            let spec = resolve_spec(spec(auth, body), &set(&[("x", "çözüldü")])).unwrap();
            let json = serde_json::to_string(&spec).unwrap();
            assert!(!json.contains("{{"), "{json}");
        }
    }

    #[test]
    fn missing_variables_of_all_fields_are_listed_but_disabled_rows_are_not() {
        let mut spec = spec(
            Auth::Bearer {
                token: "{{token}}".into(),
            },
            Body::Json {
                text: r#"{"a": {{govde}}}"#.into(),
            },
        );
        spec.headers.push(field(false, "a", "{{kapali}}"));
        let Err(error) = resolve_spec(spec, &set(&[("x", "1")])) else {
            panic!("eksik değişkenle çözülmemeliydi");
        };
        assert_eq!(error.missing, ["govde", "token"]);
    }
}
