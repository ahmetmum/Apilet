//! İstekteki sırların bulunması, ayrılması ve maskelenmesi.

use std::collections::BTreeMap;

use url::Url;

use crate::request::{Auth, Body, Field, PartValue, Proxy, RequestSpec};
use crate::template::text_fields;
use crate::variables::parse_reference;

pub const MASK: &str = "••••••";

/// Adına bakarak bir header'ın, parametrenin veya form alanının sır taşıdığını söyler.
pub fn is_sensitive_name(name: &str) -> bool {
    const MARKERS: [&str; 10] = [
        "cookie",
        "token",
        "secret",
        "password",
        "passwd",
        "apikey",
        "session",
        "signature",
        "credential",
        "authoriz",
    ];
    let name = name.trim().to_ascii_lowercase().replace('_', "-");
    MARKERS.iter().any(|marker| name.contains(marker))
        || name == "key"
        || name.ends_with("-key")
        // "author" gibi adlar sır değildir.
        || name.replace("author", "").contains("auth")
}

/// İstekten çıkarılan sırlar: alan yolu -> değer.
pub type SecretMap = BTreeMap<String, String>;

/// Sırları istekten çıkarır; yerlerine boş (URL'de maskesiz, temiz) değer koyar.
pub fn take_secrets(spec: &mut RequestSpec) -> SecretMap {
    let mut secrets = SecretMap::new();
    visit(spec, &mut |path, value, kind| {
        let cleaned = match kind {
            // Başvurunun kendisi sır değildir; yedekte ve geçmişte görünür kalır.
            Slot::Secret if is_only_reference(value) => return,
            Slot::Secret => String::new(),
            Slot::Plain => return,
            Slot::Url => strip_url(value, ""),
        };
        if cleaned != *value {
            secrets.insert(path.to_owned(), std::mem::replace(value, cleaned));
        }
    });
    secrets
}

/// [`take_secrets`] ile çıkarılan değerleri geri koyar.
pub fn restore_secrets(spec: &mut RequestSpec, mut secrets: SecretMap) {
    visit(spec, &mut |path, value, _| {
        if let Some(secret) = secrets.remove(path) {
            *value = secret;
        }
    });
}

/// Değişkenleri çözülmüş istekteki sırları gösterim için maskeler.
pub fn mask_spec(spec: &mut RequestSpec, redactor: &Redactor) {
    for field in text_fields(spec, true) {
        *field = redactor.redact(field);
    }
    visit(spec, &mut |_, value, kind| match kind {
        Slot::Secret if !value.is_empty() => MASK.clone_into(value),
        Slot::Url => *value = strip_url(value, MASK),
        Slot::Secret | Slot::Plain => {}
    });
}

/// Değer yalnızca `{{degisken}}` başvurularından ve en çok bir şema adından mı oluşuyor?
pub(crate) fn is_only_reference(value: &str) -> bool {
    let mut literal = String::new();
    let mut rest = value;
    let mut found = false;
    while let Some(start) = rest.find("{{") {
        literal.push_str(&rest[..start]);
        let Some((_, after)) = parse_reference(&rest[start..]) else {
            return false;
        };
        found = true;
        rest = after;
    }
    literal.push_str(rest);
    let literal = literal.trim().to_ascii_lowercase();
    found && matches!(literal.as_str(), "" | "bearer" | "basic" | "token")
}

/// Bilinen sır değerlerini metinlerden siler.
#[derive(Clone, Default)]
pub struct Redactor {
    /// Uzundan kısaya; biri diğerini içerebilir.
    values: Vec<String>,
}

impl Redactor {
    /// Değerlerin URL içinde kodlanmış ve küçük harfe çevrilmiş halleri de aranır.
    pub fn new(secrets: impl IntoIterator<Item = String>) -> Self {
        let mut values = Vec::new();
        for secret in secrets.into_iter().filter(|secret| !secret.is_empty()) {
            values.push(url::form_urlencoded::byte_serialize(secret.as_bytes()).collect());
            if let Ok(mut url) = Url::parse("http://h/") {
                url.set_path(&secret);
                values.push(url.path().trim_start_matches('/').to_owned());
                url.set_query(Some(&secret));
                values.push(url.query().unwrap_or_default().to_owned());
                let _ = url.set_password(Some(&secret));
                values.push(url.password().unwrap_or_default().to_owned());
            }
            values.push(secret.trim().to_owned());
            values.push(secret);
        }
        let lower: Vec<_> = values.iter().map(|value| value.to_lowercase()).collect();
        values.extend(lower);
        values.retain(|value| !value.is_empty());
        values.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        values.dedup();
        Self { values }
    }

    pub fn redact(&self, text: &str) -> String {
        let mut output = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(letter) = rest.chars().next() {
            match self.values.iter().find(|value| rest.starts_with(*value)) {
                Some(value) => {
                    output.push_str(MASK);
                    rest = &rest[value.len()..];
                }
                None => {
                    output.push(letter);
                    rest = &rest[letter.len_utf8()..];
                }
            }
        }
        output
    }
}

enum Slot {
    Secret,
    Plain,
    Url,
}

fn visit(spec: &mut RequestSpec, visitor: &mut impl FnMut(&str, &mut String, Slot)) {
    visitor("url", &mut spec.url, Slot::Url);
    visit_fields("params", &mut spec.params, visitor);
    visit_fields("headers", &mut spec.headers, visitor);
    match &mut spec.body {
        Body::Form { fields } => visit_fields("form", fields, visitor),
        Body::Multipart { parts } => {
            for (index, part) in parts.iter_mut().enumerate() {
                if let PartValue::Text { text } = &mut part.value {
                    visitor(&format!("parts.{index}"), text, slot(&part.key));
                }
            }
        }
        Body::None | Body::Json { .. } | Body::Text { .. } => {}
    }
    match &mut spec.auth {
        Auth::None | Auth::Kerberos { .. } => {}
        Auth::Basic { password, .. } => visitor("auth.password", password, Slot::Secret),
        Auth::Bearer { token } => visitor("auth.token", token, Slot::Secret),
        Auth::ApiKey { value, .. } => visitor("auth.value", value, Slot::Secret),
    }
    if let Proxy::Custom { url } = &mut spec.options.proxy {
        visitor("proxy", url, Slot::Url);
    }
}

fn visit_fields(
    prefix: &str,
    fields: &mut [Field],
    visitor: &mut impl FnMut(&str, &mut String, Slot),
) {
    for (index, field) in fields.iter_mut().enumerate() {
        visitor(
            &format!("{prefix}.{index}"),
            &mut field.value,
            slot(&field.key),
        );
    }
}

fn slot(name: &str) -> Slot {
    if is_sensitive_name(name) {
        Slot::Secret
    } else {
        Slot::Plain
    }
}

/// URL'deki `kullanici:parola@` kısmını atar, sır taşıyan sorgu değerlerini `replacement` yapar.
///
/// Kullanıcının yazdığı metin üzerinde çalışır; URL henüz geçerli olmak zorunda değildir.
pub(crate) fn strip_url(text: &str, replacement: &str) -> String {
    let keep_references = replacement.is_empty();
    let start = text.find("://").map_or(0, |at| at + 3);
    let end = text[start..]
        .find(['/', '?', '#', '\\'])
        .map_or(text.len(), |at| start + at);
    let host = text[start..end].rfind('@').map_or(start, |at| {
        let user = &text[start..start + at];
        let password = user.split_once(':').map_or(user, |(_, password)| password);
        if keep_references && is_only_reference(password) {
            start
        } else {
            start + at + 1
        }
    });
    let mut output = format!("{}{}", &text[..start], &text[host..end]);

    let rest = &text[end..];
    let (before_fragment, fragment) = match rest.find('#') {
        Some(at) => rest.split_at(at),
        None => (rest, ""),
    };
    let Some((path, query)) = before_fragment.split_once('?') else {
        return output + rest;
    };
    output.push_str(path);
    for (index, pair) in query.split('&').enumerate() {
        output.push(if index == 0 { '?' } else { '&' });
        match pair.split_once('=') {
            Some((name, value))
                if !value.is_empty()
                    && is_sensitive_name(&decode(name))
                    && !(keep_references && is_only_reference(value)) =>
            {
                output.push_str(name);
                output.push('=');
                output.push_str(replacement);
            }
            _ => output.push_str(pair),
        }
    }
    output + fragment
}

fn decode(name: &str) -> String {
    url::form_urlencoded::parse(name.as_bytes())
        .next()
        .map(|(name, _)| name.into_owned())
        .unwrap_or_default()
}

/// Gösterim için URL'deki sırları maskeler. `extra` adındaki parametre de maskelenir.
pub fn mask_url(url: &Url, extra: Option<&str>) -> String {
    let mut masked = url.clone();
    if let Some(extra) = extra
        && url.query_pairs().any(|(name, _)| name == extra)
    {
        let pairs: Vec<_> = url
            .query_pairs()
            .map(|(name, value)| {
                let value = if name == extra { MASK.into() } else { value };
                (name, value)
            })
            .collect();
        masked.query_pairs_mut().clear().extend_pairs(pairs);
    }
    // Maske okunur kalsın diye yüzde kodlaması geri çevrilir.
    let encoded: String = url::form_urlencoded::byte_serialize(MASK.as_bytes()).collect();
    strip_url(masked.as_str(), MASK).replace(&encoded, MASK)
}

/// Gösterim için header değerini maskeler; `Bearer` gibi şema adı görünür kalır.
pub fn mask_header(name: &str, value: &str) -> String {
    if !is_sensitive_name(name) {
        return value.to_owned();
    }
    let lower = name.to_ascii_lowercase();
    if lower.contains("authenticat") || lower.contains("authoriz") {
        return match value.split_once(' ') {
            Some((scheme, _)) => format!("{scheme} {MASK}"),
            // Tek kelimelik sorgular ("Negotiate") sır değildir; tek kelimelik kimlik olabilir.
            None if lower.contains("authenticat") => value.to_owned(),
            None => MASK.to_owned(),
        };
    }
    MASK.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::{ApiKeyPlacement, MultipartPart, RequestOptions};

    fn field(key: &str, value: &str) -> Field {
        Field {
            enabled: true,
            key: key.into(),
            value: value.into(),
        }
    }

    fn spec(auth: Auth, body: Body) -> RequestSpec {
        RequestSpec {
            method: "GET".into(),
            url: "https://u:SIR@host/a?access_token=SIR&b=1#x".into(),
            params: vec![field("api_key", "SIR"), field("sayfa", "2")],
            headers: vec![field("Authorization", "Bearer SIR"), field("Accept", "a")],
            body,
            auth,
            options: RequestOptions {
                timeout_ms: 0,
                follow_redirects: true,
                max_redirects: 1,
                proxy: Proxy::Custom {
                    url: "http://u:SIR@vekil:1".into(),
                },
                extra_ca_path: None,
                verify_tls: true,
            },
        }
    }

    #[test]
    fn secrets_are_removed_and_restored_exactly() {
        let auths = [
            Auth::Basic {
                username: "u".into(),
                password: "SIR".into(),
            },
            Auth::Bearer {
                token: "SIR".into(),
            },
            Auth::ApiKey {
                name: "x".into(),
                value: "SIR".into(),
                placement: ApiKeyPlacement::Query,
            },
        ];
        let bodies = [
            Body::Form {
                fields: vec![field("password", "SIR")],
            },
            Body::Multipart {
                parts: vec![MultipartPart {
                    enabled: true,
                    key: "client_secret".into(),
                    value: PartValue::Text { text: "SIR".into() },
                }],
            },
            Body::Text {
                text: "düz".into()
            },
        ];
        for (auth, body) in auths.into_iter().zip(bodies) {
            let original = serde_json::to_string(&spec(auth, body)).unwrap();
            let mut spec: RequestSpec = serde_json::from_str(&original).unwrap();
            let secrets = take_secrets(&mut spec);
            let cleaned = serde_json::to_string(&spec).unwrap();
            assert!(!cleaned.contains("SIR"), "{cleaned}");
            assert!(cleaned.contains("https://host/a?access_token=&b=1#x"));
            restore_secrets(&mut spec, secrets);
            assert_eq!(serde_json::to_string(&spec).unwrap(), original);
        }
    }

    #[test]
    fn references_are_not_treated_as_secrets() {
        let mut spec = spec(
            Auth::Bearer {
                token: "{{token}}".into(),
            },
            Body::None,
        );
        spec.url = "http://u:{{p}}@h/?token={{t}}&key=a{{t}}".into();
        spec.headers = vec![
            field("Authorization", "Bearer {{token}}"),
            field("Cookie", "a={{x}}"),
        ];
        spec.params.clear();
        spec.options.proxy = Proxy::None;
        let secrets = take_secrets(&mut spec);
        assert_eq!(spec.url, "http://u:{{p}}@h/?token={{t}}&key=");
        assert_eq!(spec.headers[0].value, "Bearer {{token}}");
        assert_eq!(spec.headers[1].value, "");
        assert_eq!(secrets.len(), 2);
    }

    #[test]
    fn redactor_finds_raw_and_url_encoded_values() {
        let secret = "Ab ç/&?#:@";
        let redactor = Redactor::new([secret.to_owned(), "Ab".to_owned()]);
        let mut url = Url::parse("http://h/").unwrap();
        url.query_pairs_mut().append_pair("x", secret);
        url.set_path(secret);
        for text in [secret, url.as_str(), "http://ab.example/"] {
            let masked = redactor.redact(text);
            assert!(!masked.to_lowercase().contains("ab"), "{masked}");
            assert!(masked.contains(MASK));
        }
        assert_eq!(Redactor::default().redact("ş"), "ş");
    }

    #[test]
    fn unfinished_urls_are_left_alone() {
        for url in [
            "",
            "host",
            "host/a?b",
            "http://",
            "a/b@c?x=1",
            "?&=&",
            "şç?ü=ö#ğ",
        ] {
            assert_eq!(strip_url(url, ""), url);
        }
        assert_eq!(strip_url("u:p@host/x", ""), "host/x");
    }

    #[test]
    fn names_are_classified() {
        for name in [
            "Authorization",
            "Cookie",
            "Set-Cookie",
            "X-Api-Key",
            "api_key",
            "key",
            "X-Auth",
            "WWW-Authenticate",
            "sessionId",
        ] {
            assert!(is_sensitive_name(name), "{name}");
        }
        for name in ["author", "Content-Type", "monkey", "sayfa", "keyword"] {
            assert!(!is_sensitive_name(name), "{name}");
        }
    }

    #[test]
    fn masks_for_display() {
        assert_eq!(mask_header("Authorization", "Bearer abc"), "Bearer ••••••");
        assert_eq!(mask_header("Authorization", "abc"), MASK);
        assert_eq!(mask_header("WWW-Authenticate", "Negotiate"), "Negotiate");
        assert_eq!(mask_header("X-Api-Key", "a b"), MASK);
        assert_eq!(mask_header("Accept", "a b"), "a b");
        let url = Url::parse("http://h/a?ozel=1&token=2&c=3").unwrap();
        assert_eq!(
            mask_url(&url, Some("ozel")),
            "http://h/a?ozel=••••••&token=••••••&c=3"
        );
    }
}
