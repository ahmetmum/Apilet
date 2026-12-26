//! Değişkenleri çözülmüş isteği cURL komutuna veya programlama dillerinde koda çevirir.

mod csharp;
mod java;
mod node;
mod python;

use serde::Deserialize;
use ts_rs::TS;
use url::Url;

use crate::import::curl;
use crate::language::text;
use crate::request::{ApiKeyPlacement, Auth, Body, Field, PartValue, Proxy, RequestSpec};
use crate::secrets::{MASK, Redactor, mask_spec};
use crate::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CodeTarget {
    Curl,
    CsharpHttpclient,
    CsharpRestsharp,
    CsharpFlurl,
    JavaHttpclient,
    JavaOkhttp,
    JavaApache,
    PythonRequests,
    PythonHttpx,
    PythonAiohttp,
    NodeFetch,
    NodeAxios,
    NodeGot,
}

pub fn format(spec: &RequestSpec, target: CodeTarget) -> String {
    if target == CodeTarget::Curl {
        return curl::format(spec);
    }
    let request = Request::new(spec);
    match target {
        CodeTarget::Curl => unreachable!("yukarıda döndü"),
        CodeTarget::CsharpHttpclient => csharp::http_client(request),
        CodeTarget::CsharpRestsharp => csharp::rest_sharp(request),
        CodeTarget::CsharpFlurl => csharp::flurl(request),
        CodeTarget::JavaHttpclient => java::http_client(request),
        CodeTarget::JavaOkhttp => java::ok_http(request),
        CodeTarget::JavaApache => java::apache(request),
        CodeTarget::PythonRequests => python::requests(request),
        CodeTarget::PythonHttpx => python::httpx(request),
        CodeTarget::PythonAiohttp => python::aiohttp(request),
        CodeTarget::NodeFetch => node::fetch(request),
        CodeTarget::NodeAxios => node::axios(request),
        CodeTarget::NodeGot => node::got(request),
    }
}

/// [`format`] gibi, ama sırlar maskeli. Maskeleme dilin kaçışlarından önce yapılır.
pub fn format_masked(mut spec: RequestSpec, target: CodeTarget, redactor: &Redactor) -> String {
    mask_spec(&mut spec, redactor);
    let encoded: String = url::form_urlencoded::byte_serialize(MASK.as_bytes()).collect();
    format(&spec, target).replace(&encoded, MASK)
}

enum HeaderText {
    Plain(String),
    /// Kodda Base64'e çevrilir; böylece maskeli parola da okunur kalır.
    Basic(String),
}

enum Content {
    None,
    Text { text: String, json: bool },
    Form(Vec<(String, String)>),
    Multipart(Vec<(String, PartValue)>),
}

struct ProxyAddress {
    url: String,
    scheme: String,
    host: String,
    port: u16,
    username: String,
    password: String,
}

/// Kod üretimine hazır istek: kapalı alanlar atılmış, kimlik header'a taşınmıştır.
struct Request {
    method: String,
    url: String,
    /// Adları birbirinden farklıdır; `Content-Type` ayrı tutulur.
    headers: Vec<(String, HeaderText)>,
    content_type: Option<String>,
    content: Content,
    kerberos: bool,
    timeout_ms: u32,
    /// `None` ise yönlendirme izlenmez.
    max_redirects: Option<u32>,
    no_proxy: bool,
    proxy: Option<ProxyAddress>,
    ca_path: Option<String>,
    verify_tls: bool,
    notes: Vec<String>,
}

impl Request {
    fn new(spec: &RequestSpec) -> Self {
        let mut url = curl::full_url(spec);
        let mut from_url = None;
        if let Ok(mut parsed) = Url::parse(&url) {
            if !parsed.username().is_empty() || parsed.password().is_some() {
                from_url = Some(format!(
                    "{}:{}",
                    decode(parsed.username()),
                    decode(parsed.password().unwrap_or_default())
                ));
                let _ = parsed.set_username("");
                let _ = parsed.set_password(None);
            }
            parsed.set_fragment(None);
            url = parsed.into();
        }

        let mut headers: Vec<(String, String)> = Vec::new();
        for (name, value) in active(&spec.headers) {
            let value = value.trim();
            match headers
                .iter_mut()
                .find(|(known, _)| known.eq_ignore_ascii_case(&name))
            {
                // Çoğu kütüphane sözlük aldığı için yinelenen header tek satırda birleştirilir.
                Some((_, old)) => {
                    let separator = if name.eq_ignore_ascii_case("cookie") {
                        "; "
                    } else {
                        ", "
                    };
                    *old = format!("{old}{separator}{value}");
                }
                None => headers.push((name, value.to_owned())),
            }
        }
        let content_type = headers
            .iter()
            .position(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map(|index| headers.remove(index).1);

        let (content, default_type) = match &spec.body {
            Body::None => (Content::None, None),
            Body::Json { text } => (
                Content::Text {
                    text: text.clone(),
                    json: true,
                },
                Some("application/json"),
            ),
            Body::Text { text } => (
                Content::Text {
                    text: text.clone(),
                    json: false,
                },
                Some("text/plain; charset=utf-8"),
            ),
            Body::Form { fields } => (
                Content::Form(active(fields).collect()),
                Some("application/x-www-form-urlencoded"),
            ),
            Body::Multipart { parts } => (
                Content::Multipart(
                    parts
                        .iter()
                        .filter(|part| part.enabled && !part.key.trim().is_empty())
                        .map(|part| (part.key.clone(), part.value.clone()))
                        .collect(),
                ),
                None,
            ),
        };
        let content_type = match content {
            // Sınır (boundary) değerini kütüphane üretir.
            Content::Multipart(_) => None,
            _ => content_type.or(default_type.map(str::to_owned)),
        };

        let mut headers: Vec<_> = headers
            .into_iter()
            .map(|(name, value)| (name, HeaderText::Plain(value)))
            .collect();
        let credential = match &spec.auth {
            Auth::Basic { username, password } => Some((
                "Authorization".to_owned(),
                HeaderText::Basic(format!("{username}:{password}")),
            )),
            Auth::Bearer { token } => Some((
                "Authorization".to_owned(),
                HeaderText::Plain(format!("Bearer {}", token.trim())),
            )),
            Auth::ApiKey {
                name,
                value,
                placement: ApiKeyPlacement::Header,
            } => Some((name.trim().to_owned(), HeaderText::Plain(value.clone()))),
            Auth::None => {
                from_url.map(|pair| ("Authorization".to_owned(), HeaderText::Basic(pair)))
            }
            Auth::ApiKey { .. } | Auth::Kerberos { .. } => None,
        };
        if let Some((name, value)) = credential {
            headers.retain(|(known, _)| !known.eq_ignore_ascii_case(&name));
            headers.push((name, value));
        }

        let options = &spec.options;
        let proxy = match &options.proxy {
            Proxy::Custom { url } => parse_proxy(url),
            Proxy::System | Proxy::None => None,
        };
        Self {
            method: spec.method.trim().to_owned(),
            url,
            headers,
            content_type,
            content,
            kerberos: matches!(spec.auth, Auth::Kerberos { .. }),
            timeout_ms: options.timeout_ms,
            max_redirects: options.follow_redirects.then_some(options.max_redirects),
            no_proxy: options.proxy == Proxy::None,
            proxy,
            ca_path: options
                .extra_ca_path
                .clone()
                .filter(|path| !path.trim().is_empty()),
            verify_tls: options.verify_tls,
            notes: Vec::new(),
        }
    }

    fn note(&mut self, text: impl Into<String>) {
        self.notes.push(text.into());
    }

    fn note_kerberos(&mut self) {
        if self.kerberos {
            self.note(text(
                "Kerberos kimliği koda aktarılmadı; bu yöntem için ek kütüphane gerekir.",
                "Kerberos authentication is not included; this method needs an extra library.",
            ));
        }
    }

    fn note_ca(&mut self) {
        if let Some(path) = &self.ca_path {
            self.notes.push(tr!(
                "Ek CA dosyası koda aktarılmadı: {}",
                "The additional CA file is not included: {}",
                comment(path)
            ));
        }
    }

    /// Sınır verilemeyen kütüphanede, varsayılandan farklı sınır not edilir.
    fn note_max_redirects(&mut self) {
        if let Some(limit) = self.max_redirects.filter(|limit| *limit != 10) {
            self.note(tr!(
                "En çok yönlendirme sayısı ({limit}) koda aktarılmadı.",
                "The maximum number of redirects ({limit}) is not included."
            ));
        }
    }

    fn note_proxy_login(&mut self) {
        if self
            .proxy
            .as_ref()
            .is_some_and(|proxy| !proxy.username.is_empty())
        {
            self.note(text(
                "Vekil sunucunun kullanıcı adı ve parolası koda aktarılmadı.",
                "The proxy username and password are not included.",
            ));
        }
    }

    fn seconds(&self) -> String {
        (f64::from(self.timeout_ms) / 1000.0).to_string()
    }

    fn has_files(&self) -> bool {
        matches!(&self.content, Content::Multipart(parts)
            if parts.iter().any(|(_, value)| matches!(value, PartValue::File { .. })))
    }

    fn has_basic(&self) -> bool {
        self.headers
            .iter()
            .any(|(_, value)| matches!(value, HeaderText::Basic(_)))
    }

    fn comments(&self, prefix: &str) -> Vec<String> {
        self.notes
            .iter()
            .map(|note| format!("{prefix} {note}"))
            .collect()
    }
}

/// Etkin alanlar; boş adlar gönderilmez.
fn active(fields: &[Field]) -> impl Iterator<Item = (String, String)> {
    fields
        .iter()
        .filter(|field| field.enabled && !field.key.trim().is_empty())
        .map(|field| (field.key.trim().to_owned(), field.value.clone()))
}

fn parse_proxy(address: &str) -> Option<ProxyAddress> {
    let address = address.trim();
    let address = if address.contains("://") {
        address.to_owned()
    } else {
        format!("http://{address}")
    };
    let parsed = Url::parse(&address).ok()?;
    Some(ProxyAddress {
        scheme: parsed.scheme().to_owned(),
        host: parsed.host_str()?.to_owned(),
        port: parsed.port_or_known_default().unwrap_or(80),
        username: decode(parsed.username()),
        password: decode(parsed.password().unwrap_or_default()),
        url: address,
    })
}

/// `%XX` yazımını açar; `+` olduğu gibi kalır.
fn decode(text: &str) -> String {
    let text = format!("={}", text.replace('+', "%2B"));
    url::form_urlencoded::parse(text.as_bytes())
        .next()
        .map(|(_, value)| value.into_owned())
        .unwrap_or_default()
}

fn encode_form(fields: &[(String, String)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(fields)
        .finish()
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Yorum satırından çıkıp koda karışabilecek satır sonlarını siler.
fn comment(text: &str) -> String {
    // Java `\u` dizisini yorumda da işler.
    text.replace('\\', "/")
        .chars()
        .filter(|letter| !letter.is_control() && !matches!(letter, '\u{2028}' | '\u{2029}'))
        .collect()
}

fn escape(text: &str, quote: char) -> String {
    let mut output = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            letter if letter == quote => output.extend(['\\', letter]),
            letter if letter.is_control() || matches!(letter, '\u{2028}' | '\u{2029}') => {
                output.push_str(&format!("\\u{:04x}", u32::from(letter)));
            }
            letter => output.push(letter),
        }
    }
    output
}

/// Dört dilde de geçerli, çift tırnaklı metin.
fn string(text: &str) -> String {
    format!("\"{}\"", escape(text, '"'))
}

/// Tek tırnağın da metin sayıldığı diller için; JSON'da ters bölü kalabalığını önler.
fn short_string(text: &str) -> String {
    if text.contains('"') && !text.contains('\'') {
        format!("'{}'", escape(text, '\''))
    } else {
        string(text)
    }
}

/// Çok satırlı metni satır satır toplar.
fn concatenated(text: &str, indent: &str) -> String {
    let lines: Vec<_> = text.split_inclusive('\n').map(string).collect();
    if lines.is_empty() {
        return "\"\"".into();
    }
    lines.join(&format!(" +\n{indent}"))
}

/// Çok satırlı yazımda olduğu gibi durabilecek metin mi?
fn is_block(text: &str) -> bool {
    text.contains('\n')
        && !text
            .chars()
            .any(|letter| letter.is_control() && !matches!(letter, '\n' | '\t'))
        && !text.contains(['\u{2028}', '\u{2029}'])
}

/// Üç çift tırnak arasına yazılacak metin; tırnaklar kapanış sayılamaz.
fn escape_block(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        let closes = letter == '"' && matches!(letters.peek(), None | Some('"'));
        if closes || letter == '\\' {
            output.push('\\');
        }
        output.push(letter);
    }
    output
}

fn indented(text: &str, indent: &str) -> String {
    text.split('\n')
        .map(|line| format!("{indent}{line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [CodeTarget; 13] = [
        CodeTarget::Curl,
        CodeTarget::CsharpHttpclient,
        CodeTarget::CsharpRestsharp,
        CodeTarget::CsharpFlurl,
        CodeTarget::JavaHttpclient,
        CodeTarget::JavaOkhttp,
        CodeTarget::JavaApache,
        CodeTarget::PythonRequests,
        CodeTarget::PythonHttpx,
        CodeTarget::PythonAiohttp,
        CodeTarget::NodeFetch,
        CodeTarget::NodeAxios,
        CodeTarget::NodeGot,
    ];

    fn field(key: &str, value: &str) -> Field {
        Field {
            enabled: true,
            key: key.into(),
            value: value.into(),
        }
    }

    #[test]
    fn secrets_are_masked_in_every_target() {
        for auth in [
            Auth::Basic {
                username: "u".into(),
                password: "ACIK-1".into(),
            },
            Auth::Bearer {
                token: "ACIK-2".into(),
            },
            Auth::ApiKey {
                name: "k".into(),
                value: "ACIK-3".into(),
                placement: ApiKeyPlacement::Query,
            },
        ] {
            let mut spec = RequestSpec::new("POST", "http://a:ACIK-4@h/?token=ACIK-5".into());
            spec.headers = vec![field("X-Api-Key", "ACIK-6"), field("X", "ACIK-7")];
            spec.body = Body::Form {
                fields: vec![field("password", "ACIK-8")],
            };
            spec.auth = auth;
            for target in ALL {
                let redactor = Redactor::new(["ACIK-7".to_owned()]);
                let code = format_masked(spec.clone(), target, &redactor);
                assert!(!code.contains("ACIK"), "{target:?}: {code}");
                assert!(code.contains(MASK), "{target:?}: {code}");
            }
        }
    }

    #[test]
    fn disabled_and_unnamed_fields_are_left_out() {
        let mut spec = RequestSpec::new("GET", "h/x".into());
        let closed = Field {
            enabled: false,
            ..field("X-Kapali", "KAPALI")
        };
        spec.headers = vec![closed.clone(), field(" ", "KAPALI")];
        spec.params = vec![closed];
        for target in ALL {
            let code = format(&spec, target);
            assert!(!code.contains("KAPALI"), "{target:?}: {code}");
            assert!(code.contains("http://h/x"), "{target:?}: {code}");
        }
    }

    #[test]
    fn settings_that_a_target_cannot_express_are_noted() {
        let mut spec = RequestSpec::new("GET", "https://h/".into());
        spec.auth = Auth::Kerberos {
            spn: None,
            delegate: false,
        };
        spec.options.extra_ca_path = Some("C:\\u\nca.pem".into());
        let java = format(&spec, CodeTarget::JavaHttpclient);
        assert!(java.contains("// Kerberos"), "{java}");
        // Yol yorumdan çıkamaz; `\\u` Java'da yorum içinde de işlenir.
        assert!(java.contains(": C:/uca.pem\n"), "{java}");
        let csharp = format(&spec, CodeTarget::CsharpHttpclient);
        assert!(csharp.contains("\"Negotiate\""), "{csharp}");
        assert!(!csharp.contains("UseDefaultCredentials"), "{csharp}");
    }

    #[test]
    fn text_cannot_leave_its_quotes() {
        assert_eq!(string("a\"\\\n\u{1}\u{2028}"), r#""a\"\\\n\u0001\u2028""#);
        assert_eq!(short_string("{\"a\":1}"), "'{\"a\":1}'");
        assert_eq!(short_string("\"'"), r#""\"'""#);
        assert_eq!(escape_block("\"\"\"\"a\\\""), r#"\"\"\""a\\\""#);
    }

    #[test]
    fn python_requests_code_is_readable() {
        let mut spec = RequestSpec::new("POST", "https://h/a".into());
        spec.params = vec![field("q", "1 2")];
        spec.body = Body::Json {
            text: "{\"ad\": \"Ali\"}".into(),
        };
        spec.auth = Auth::Bearer { token: "t".into() };
        assert_eq!(
            format(&spec, CodeTarget::PythonRequests),
            r#"import requests

url = "https://h/a?q=1+2"
headers = {
    "Content-Type": "application/json",
    "Authorization": "Bearer t",
}
body = '{"ad": "Ali"}'.encode("utf-8")

response = requests.request(
    "POST",
    url,
    headers=headers,
    data=body,
    timeout=30,
)
print(response.status_code)
print(response.text)
"#
        );
    }
}
