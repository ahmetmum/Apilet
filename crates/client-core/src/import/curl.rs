//! cURL komutunu isteğe, isteği cURL komutuna çevirir.

use crate::language::text;
use crate::tr;
use serde::Serialize;
use ts_rs::TS;
use url::Url;

use super::{ImportError, Notes, has_header};
use crate::request::{
    ApiKeyPlacement, Auth, Body, Field, MultipartPart, PartValue, Proxy, RequestSpec,
};
use crate::secrets::{MASK, Redactor, mask_spec};

#[derive(Clone, Serialize, TS)]
#[ts(export)]
pub struct CurlImport {
    pub spec: RequestSpec,
    pub notes: Vec<String>,
}

const DATA: [&str; 6] = [
    "--data",
    "--data-ascii",
    "--data-raw",
    "--data-binary",
    "--data-urlencode",
    "--json",
];
/// İsteğin kendisini değiştirmeyen, değer almayan seçenekler.
const IGNORED: [&str; 14] = [
    "--compressed",
    "--location",
    "--silent",
    "--show-error",
    "--verbose",
    "--include",
    "--fail",
    "--http1.1",
    "--http2",
    "--no-buffer",
    "--globoff",
    "--progress-bar",
    "--no-progress-meter",
    "--location-trusted",
];
/// Desteklenmeyen ama değer aldığı bilinen seçenekler.
const UNSUPPORTED_WITH_VALUE: [&str; 17] = [
    "--output",
    "--write-out",
    "--cookie-jar",
    "--cert",
    "--key",
    "--resolve",
    "--interface",
    "--retry",
    "--connect-timeout",
    "--range",
    "--cert-type",
    "--ciphers",
    "--aws-sigv4",
    "--noproxy",
    "--proxy-user",
    "--upload-file",
    "--config",
];

fn long_name(short: char) -> Option<&'static str> {
    Some(match short {
        'X' => "--request",
        'H' => "--header",
        'd' => "--data",
        'F' => "--form",
        'u' => "--user",
        'A' => "--user-agent",
        'e' => "--referer",
        'b' => "--cookie",
        'G' => "--get",
        'I' => "--head",
        'L' => "--location",
        'k' => "--insecure",
        'x' => "--proxy",
        'm' => "--max-time",
        's' => "--silent",
        'S' => "--show-error",
        'v' => "--verbose",
        'i' => "--include",
        'f' => "--fail",
        'N' => "--no-buffer",
        'g' => "--globoff",
        '#' => "--progress-bar",
        'o' => "--output",
        'w' => "--write-out",
        'c' => "--cookie-jar",
        'E' => "--cert",
        'r' => "--range",
        'U' => "--proxy-user",
        'T' => "--upload-file",
        'K' => "--config",
        _ => return None,
    })
}

fn takes_value(name: &str) -> bool {
    DATA.contains(&name)
        || UNSUPPORTED_WITH_VALUE.contains(&name)
        || matches!(
            name,
            "--request"
                | "--header"
                | "--form"
                | "--form-string"
                | "--user"
                | "--user-agent"
                | "--referer"
                | "--cookie"
                | "--proxy"
                | "--max-time"
                | "--max-redirs"
                | "--cacert"
                | "--url"
                | "--oauth2-bearer"
                | "--delegation"
        )
}

pub fn parse(command: &str) -> Result<CurlImport, ImportError> {
    let mut words = split(command)?.into_iter();
    let program = words.next().unwrap_or_default();
    if !matches!(program.as_str(), "curl" | "curl.exe") {
        return Err(ImportError::Curl(text(
            "komut curl ile başlamalı",
            "the command must start with curl",
        )));
    }
    let mut parser = Parser::new();
    while let Some(word) = words.next() {
        if word.starts_with("--") {
            let value = takes_value(&word).then(|| words.next()).flatten();
            parser.option(&word, value)?;
        } else if let Some(letters) = word.strip_prefix('-').filter(|rest| !rest.is_empty()) {
            // `-sSLk` ve `-XPOST` yazımları.
            for (at, letter) in letters.char_indices() {
                let Some(name) = long_name(letter) else {
                    parser.unsupported(&format!("-{letter}"));
                    continue;
                };
                if takes_value(name) {
                    let joined = &letters[at + letter.len_utf8()..];
                    let value = if joined.is_empty() {
                        words.next()
                    } else {
                        Some(joined.to_owned())
                    };
                    parser.option(name, value)?;
                    break;
                }
                parser.option(name, None)?;
            }
        } else {
            parser.url(word);
        }
    }
    parser.finish()
}

struct Parser {
    spec: RequestSpec,
    method: Option<String>,
    data: Vec<String>,
    parts: Vec<MultipartPart>,
    json: bool,
    get: bool,
    head: bool,
    negotiate: bool,
    delegate: bool,
    notes: Notes,
}

impl Parser {
    fn new() -> Self {
        Self {
            spec: RequestSpec::new("GET", String::new()),
            method: None,
            data: Vec::new(),
            parts: Vec::new(),
            json: false,
            get: false,
            head: false,
            negotiate: false,
            delegate: false,
            notes: Notes::default(),
        }
    }

    fn unsupported(&mut self, option: &str) {
        self.notes.add(tr!(
            "cURL seçeneği desteklenmiyor: {option}",
            "Unsupported cURL option: {option}"
        ));
    }

    fn url(&mut self, url: String) {
        if self.spec.url.is_empty() {
            self.spec.url = url;
        } else {
            self.notes.add(text(
                "Yalnızca ilk adres alındı",
                "Only the first address was imported",
            ));
        }
    }

    fn header(&mut self, key: &str, value: &str) {
        self.spec.headers.push(Field {
            enabled: true,
            key: key.trim().into(),
            value: value.trim().into(),
        });
    }

    fn option(&mut self, name: &str, value: Option<String>) -> Result<(), ImportError> {
        if takes_value(name) && value.is_none() {
            return Err(ImportError::Curl(text(
                "bir seçeneğin değeri eksik",
                "an option is missing its value",
            )));
        }
        let value = value.unwrap_or_default();
        match name {
            "--request" => self.method = Some(value),
            "--url" => self.url(value),
            "--header" => match value.split_once(':') {
                // `Ad:` curl'de header'ı kaldırır, `Ad;` boş gönderir.
                Some((_, content)) if content.trim().is_empty() => {}
                Some((key, _)) if key.trim().eq_ignore_ascii_case("content-length") => {}
                Some((key, content)) => self.header(key, content),
                None => self.header(value.trim_end_matches(';'), ""),
            },
            "--user-agent" => self.header("User-Agent", &value),
            "--referer" => self.header("Referer", &value),
            "--cookie" if value.contains('=') => self.header("Cookie", &value),
            "--cookie" => self.unsupported(text("--cookie <dosya>", "--cookie <file>")),
            "--data" | "--data-ascii" | "--data-binary" | "--json" if value.starts_with('@') => {
                self.notes.add(tr!(
                    "Dosyadan gövde okunmadı: {}",
                    "The body was not read from the file: {}",
                    &value[1..]
                ));
            }
            "--json" => {
                self.json = true;
                self.data.push(value);
            }
            "--data" | "--data-ascii" | "--data-raw" | "--data-binary" => self.data.push(value),
            "--data-urlencode" => {
                let (key, content) = value.split_once('=').unwrap_or(("", &value));
                if key.contains('@') || (key.is_empty() && content.contains('@')) {
                    self.unsupported(text("--data-urlencode <dosya>", "--data-urlencode <file>"));
                }
                let encoded: String =
                    url::form_urlencoded::byte_serialize(content.as_bytes()).collect();
                self.data.push(if key.is_empty() {
                    encoded
                } else {
                    format!("{key}={encoded}")
                });
            }
            "--form" | "--form-string" => self.form(&value, name == "--form"),
            "--user" => {
                let (username, password) = value.split_once(':').unwrap_or((&value, ""));
                self.spec.auth = Auth::Basic {
                    username: username.into(),
                    password: password.into(),
                };
            }
            "--oauth2-bearer" => self.spec.auth = Auth::Bearer { token: value },
            "--negotiate" => self.negotiate = true,
            "--delegation" => self.delegate = value == "always",
            "--ntlm" => self.notes.add(text(
                "NTLM desteklenmiyor; kimlik doğrulamayı elle seçin",
                "NTLM is not supported; choose the authentication manually",
            )),
            "--get" => self.get = true,
            "--head" => self.head = true,
            "--insecure" => {
                self.spec.options.verify_tls = false;
                self.notes.add(text(
                    "Komuttaki -k nedeniyle bu istekte SSL doğrulaması kapalı",
                    "SSL verification is off for this request because of -k in the command",
                ));
            }
            "--proxy" => self.spec.options.proxy = Proxy::Custom { url: value },
            "--cacert" => self.spec.options.extra_ca_path = Some(value),
            "--max-time" => {
                let seconds: f64 = value.parse().map_err(|_| {
                    ImportError::Curl(text(
                        "--max-time sayı olmalı",
                        "--max-time must be a number",
                    ))
                })?;
                self.spec.options.timeout_ms = (seconds * 1000.0) as u32;
            }
            "--max-redirs" => {
                self.spec.options.max_redirects = value.parse().unwrap_or(u32::MAX);
            }
            name if IGNORED.contains(&name) => {}
            name => self.unsupported(name),
        }
        Ok(())
    }

    fn form(&mut self, text: &str, allow_file: bool) {
        let (key, content) = text.split_once('=').unwrap_or((text, ""));
        let value = if allow_file && content.starts_with(['@', '<']) {
            if content.starts_with('<') {
                self.unsupported(crate::language::text(
                    "--form ad=<dosya",
                    "--form name=<file",
                ));
            }
            let (path, extra) = match content[1..].strip_prefix('"') {
                Some(quoted) => unquote(quoted),
                None => {
                    let (path, extra) = content[1..].split_once(';').unwrap_or((&content[1..], ""));
                    (path.to_owned(), extra)
                }
            };
            if !extra.trim_matches(';').trim().is_empty() {
                self.notes.add(tr!(
                    "\"{key}\" parçasının ek ayarları aktarılmadı",
                    "Extra settings of part \"{key}\" were not imported"
                ));
            }
            PartValue::File { path }
        } else {
            PartValue::Text {
                text: content.into(),
            }
        };
        self.parts.push(MultipartPart {
            enabled: true,
            key: key.into(),
            value,
        });
    }

    fn finish(mut self) -> Result<CurlImport, ImportError> {
        if self.spec.url.trim().is_empty() {
            return Err(ImportError::Curl(text("adres yok", "there is no address")));
        }
        if self.negotiate {
            self.spec.auth = Auth::Kerberos {
                spn: None,
                delegate: self.delegate,
            };
        }
        let has_body = !self.data.is_empty() || !self.parts.is_empty();
        let method = match self.method {
            Some(method) => method,
            None if self.head => "HEAD".into(),
            None if has_body && !self.get => "POST".into(),
            None => "GET".into(),
        };
        self.spec.method = method;
        let data = self.data.join(if self.json { "" } else { "&" });
        if !self.parts.is_empty() {
            self.spec
                .headers
                .retain(|field| !field.key.eq_ignore_ascii_case("content-type"));
            self.spec.body = Body::Multipart { parts: self.parts };
        } else if self.get && !data.is_empty() {
            let separator = if self.spec.url.contains('?') {
                '&'
            } else {
                '?'
            };
            self.spec.url = format!("{}{separator}{data}", self.spec.url);
        } else if !data.is_empty() {
            let kind = self
                .spec
                .headers
                .iter()
                .find(|field| field.key.eq_ignore_ascii_case("content-type"))
                .map(|field| field.value.to_ascii_lowercase());
            self.spec.body = match kind {
                None if self.json => Body::Json { text: data },
                Some(kind) if kind.contains("json") => Body::Json { text: data },
                Some(kind) if !kind.contains("x-www-form-urlencoded") => Body::Text { text: data },
                kind => form_or_text(data, &mut self.spec, kind.is_none()),
            };
        }
        Ok(CurlImport {
            spec: self.spec,
            notes: self.notes.0,
        })
    }
}

/// Gövde, form olarak yeniden yazıldığında aynı kalıyorsa düzenlenebilir forma çevrilir.
fn form_or_text(data: String, spec: &mut RequestSpec, add_header: bool) -> Body {
    let fields: Vec<_> = url::form_urlencoded::parse(data.as_bytes())
        .map(|(key, value)| Field {
            enabled: true,
            key: key.into_owned(),
            value: value.into_owned(),
        })
        .collect();
    let same = encode_form(&fields) == data && fields.iter().all(|f| !f.key.trim().is_empty());
    if same {
        return Body::Form { fields };
    }
    if add_header {
        spec.headers.push(Field {
            enabled: true,
            key: "Content-Type".into(),
            value: "application/x-www-form-urlencoded".into(),
        });
    }
    Body::Text { text: data }
}

fn encode_form(fields: &[Field]) -> String {
    let active = fields
        .iter()
        .filter(|field| field.enabled && !field.key.trim().is_empty());
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(active.map(|field| (&field.key, &field.value)))
        .finish()
}

/// Kapanan tırnağa kadar olan metin ve kalanı; `\"` ile `\\` açılır.
fn unquote(text: &str) -> (String, &str) {
    let mut output = String::new();
    let mut letters = text.char_indices();
    while let Some((at, letter)) = letters.next() {
        match letter {
            '"' => return (output, &text[at + 1..]),
            '\\' => match letters.next() {
                Some((_, next)) => output.push(next),
                None => output.push('\\'),
            },
            _ => output.push(letter),
        }
    }
    (output, "")
}

/// Komutu kabuk gibi sözcüklere böler. Bash ve Windows cmd (`^`) yazımlarını tanır.
fn split(command: &str) -> Result<Vec<String>, ImportError> {
    let command = command.replace("\r\n", "\n");
    let cmd = command.contains("^\"") || command.contains("^\n");
    let command = if cmd { strip_carets(&command) } else { command };
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut letters = command.trim().chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' if !cmd => match letters.next() {
                // Satır sonundaki `\` komutu sürdürür.
                Some('\n') | None => {}
                Some(next) => word.get_or_insert_default().push(next),
            },
            '\'' if !cmd => {
                let word = word.get_or_insert_default();
                loop {
                    match letters.next() {
                        Some('\'') => break,
                        Some(next) => word.push(next),
                        None => {
                            return Err(ImportError::Curl(text(
                                "kapanmayan tırnak",
                                "unclosed quote",
                            )));
                        }
                    }
                }
            }
            '$' if !cmd && letters.peek() == Some(&'\'') => {
                letters.next();
                ansi_quoted(&mut letters, word.get_or_insert_default())?;
            }
            '"' => {
                let word = word.get_or_insert_default();
                loop {
                    match letters.next() {
                        Some('"') => break,
                        Some('\\') => match letters.next() {
                            Some('\n') if !cmd => {}
                            Some(next @ ('"' | '\\')) => word.push(next),
                            Some(next @ ('$' | '`')) if !cmd => word.push(next),
                            Some(next) => word.extend(['\\', next]),
                            None => {
                                return Err(ImportError::Curl(text(
                                    "kapanmayan tırnak",
                                    "unclosed quote",
                                )));
                            }
                        },
                        Some(next) => word.push(next),
                        None => {
                            return Err(ImportError::Curl(text(
                                "kapanmayan tırnak",
                                "unclosed quote",
                            )));
                        }
                    }
                }
            }
            letter if letter.is_whitespace() => words.extend(word.take()),
            letter => word.get_or_insert_default().push(letter),
        }
    }
    words.extend(word);
    Ok(words)
}

/// `^x` -> `x`; satır sonundaki `^` komutu sürdürür, ardından gelen boş satır ise satır sonudur.
fn strip_carets(text: &str) -> String {
    let mut output = String::new();
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter != '^' {
            output.push(letter);
            continue;
        }
        match letters.next() {
            Some('\n') if letters.peek() == Some(&'\n') => {
                letters.next();
                output.push('\n');
            }
            Some('\n') => output.push(' '),
            Some(next) => output.push(next),
            None => {}
        }
    }
    output
}

/// Bash'in `$'...'` yazımı; tarayıcılar satır sonu ve ünlem içeren gövdede bunu kullanır.
fn ansi_quoted(
    letters: &mut std::iter::Peekable<std::str::Chars<'_>>,
    word: &mut String,
) -> Result<(), ImportError> {
    let open = || ImportError::Curl(text("kapanmayan tırnak", "unclosed quote"));
    let mut units: Vec<u16> = Vec::new();
    loop {
        let letter = letters.next().ok_or_else(open)?;
        let value = match letter {
            '\'' => break,
            '\\' => match letters.next().ok_or_else(open)? {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                kind @ ('u' | 'x') => {
                    let mut digits = String::new();
                    let limit = if kind == 'u' { 4 } else { 2 };
                    while digits.len() < limit
                        && let Some(digit) = letters.next_if(char::is_ascii_hexdigit)
                    {
                        digits.push(digit);
                    }
                    let unit = u16::from_str_radix(&digits, 16).map_err(|_| {
                        ImportError::Curl(text("geçersiz kaçış dizisi", "invalid escape sequence"))
                    })?;
                    // Vekil çiftler iki ayrı \u olarak gelir; sonda birleştirilir.
                    units.push(unit);
                    continue;
                }
                other => other,
            },
            other => other,
        };
        units.extend(value.encode_utf16(&mut [0; 2]).iter());
    }
    word.push_str(&String::from_utf16_lossy(&units));
    Ok(())
}

/// Değişkenleri çözülmüş isteği bash için cURL komutuna çevirir.
pub fn format(spec: &RequestSpec) -> String {
    let mut arguments: Vec<Vec<String>> = Vec::new();
    let mut add = |parts: &[&str]| {
        arguments.push(parts.iter().map(|part| quote(part)).collect());
    };
    let url = full_url(spec);
    if url.contains(['[', ']', '{', '}']) {
        add(&["--globoff"]);
    }
    let method = spec.method.trim();
    let has_body = !matches!(spec.body, Body::None);
    match method {
        "GET" if !has_body => {}
        "HEAD" if !has_body => add(&["--head"]),
        "POST" if has_body => {}
        method => add(&["-X", method]),
    }
    add(&[&url]);
    let headers = spec
        .headers
        .iter()
        .filter(|field| field.enabled && !field.key.trim().is_empty());
    for field in headers {
        let (key, value) = (field.key.trim(), field.value.trim());
        if value.is_empty() {
            add(&["-H", &format!("{key};")]);
        } else {
            add(&["-H", &format!("{key}: {value}")]);
        }
    }
    match &spec.auth {
        Auth::None => {}
        Auth::Basic { username, password } => add(&["-u", &format!("{username}:{password}")]),
        Auth::Bearer { token } => add(&["-H", &format!("Authorization: Bearer {token}")]),
        Auth::ApiKey {
            name,
            value,
            placement: ApiKeyPlacement::Header,
        } => add(&["-H", &format!("{name}: {value}")]),
        // URL'ye eklendi.
        Auth::ApiKey { .. } => {}
        Auth::Kerberos { delegate, .. } => {
            add(&["--negotiate", "-u", ":"]);
            if *delegate {
                add(&["--delegation", "always"]);
            }
        }
    }
    let typed = has_header(spec, "content-type");
    match &spec.body {
        Body::None => {}
        Body::Json { text } => {
            if !typed {
                add(&["-H", "Content-Type: application/json"]);
            }
            add(&["--data-raw", text]);
        }
        Body::Text { text } => {
            if !typed {
                add(&["-H", "Content-Type: text/plain; charset=utf-8"]);
            }
            add(&["--data-raw", text]);
        }
        Body::Form { fields } => add(&["--data-raw", &encode_form(fields)]),
        Body::Multipart { parts } => {
            let parts = parts
                .iter()
                .filter(|part| part.enabled && !part.key.trim().is_empty());
            for part in parts {
                match &part.value {
                    PartValue::Text { text } => {
                        add(&["--form-string", &format!("{}={text}", part.key)]);
                    }
                    PartValue::File { path } => {
                        let path = path.replace('\\', "\\\\").replace('"', "\\\"");
                        add(&["-F", &format!("{}=@\"{path}\"", part.key)]);
                    }
                }
            }
        }
    }
    let options = &spec.options;
    if options.follow_redirects {
        add(&["-L", "--max-redirs", &options.max_redirects.to_string()]);
    }
    if options.timeout_ms > 0 {
        let seconds = f64::from(options.timeout_ms) / 1000.0;
        add(&["--max-time", &seconds.to_string()]);
    }
    match &options.proxy {
        Proxy::System => {}
        Proxy::None => add(&["--noproxy", "*"]),
        Proxy::Custom { url } => add(&["-x", url]),
    }
    if let Some(path) = options.extra_ca_path.as_deref().filter(|p| !p.is_empty()) {
        add(&["--cacert", path]);
    }
    if !options.verify_tls {
        add(&["--insecure"]);
    }
    let lines: Vec<_> = arguments.iter().map(|words| words.join(" ")).collect();
    format!("curl {}", lines.join(" \\\n  "))
}

/// [`format`] gibi, ama sırlar maskeli. Maskeleme kabuk kaçışından önce yapılır.
pub fn format_masked(mut spec: RequestSpec, redactor: &Redactor) -> String {
    mask_spec(&mut spec, redactor);
    let encoded: String = url::form_urlencoded::byte_serialize(MASK.as_bytes()).collect();
    format(&spec).replace(&encoded, MASK)
}

/// Parametreler ve URL'ye eklenen API key dahil adres.
fn full_url(spec: &RequestSpec) -> String {
    let text = spec.url.trim();
    let text = if text.contains("://") {
        text.to_owned()
    } else {
        format!("http://{text}")
    };
    let mut pairs: Vec<(&str, &str)> = spec
        .params
        .iter()
        .filter(|field| field.enabled && !field.key.trim().is_empty())
        .map(|field| (field.key.trim(), &*field.value))
        .collect();
    if let Auth::ApiKey {
        name,
        value,
        placement: ApiKeyPlacement::Query,
    } = &spec.auth
    {
        pairs.push((name, value));
    }
    match Url::parse(&text) {
        Ok(mut url) => {
            if !pairs.is_empty() {
                url.query_pairs_mut().extend_pairs(pairs);
            }
            url.into()
        }
        Err(_) => text,
    }
}

fn quote(word: &str) -> String {
    let safe = |letter: char| letter.is_ascii_alphanumeric() || "-_./:=@%+,".contains(letter);
    if !word.is_empty() && word.chars().all(safe) {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(spec: &RequestSpec) -> String {
        serde_json::to_string(spec).unwrap()
    }

    fn header<'s>(spec: &'s RequestSpec, name: &str) -> Option<&'s str> {
        let found = spec
            .headers
            .iter()
            .find(|f| f.key.eq_ignore_ascii_case(name));
        found.map(|field| &*field.value)
    }

    #[test]
    fn browser_command_for_bash_is_parsed() {
        let command = "curl 'https://h/a?x=1&y=2' \\\n  -H 'accept: */*' \\\n  -H 'content-type: application/json' \\\n  -b 'a=1; b=2' \\\n  --data-raw $'{\"ad\":\"it\\'s \\u015f \\ud83d\\ude00\\u0021\\n\"}' \\\n  --compressed --insecure";
        let CurlImport { spec, notes } = parse(command).unwrap();
        assert_eq!((&*spec.method, &*spec.url), ("POST", "https://h/a?x=1&y=2"));
        assert_eq!(header(&spec, "cookie"), Some("a=1; b=2"));
        assert!(matches!(&spec.body, Body::Json { text } if text == "{\"ad\":\"it's ş 😀!\n\"}"));
        assert!(!spec.options.verify_tls);
        assert_eq!(notes.len(), 1);
    }

    #[test]
    fn browser_command_for_cmd_is_parsed() {
        let command = "curl ^\"https://h/a?x=1^&y=2^\" ^\r\n  -H ^\"content-type: application/json^\" ^\r\n  --data-raw ^\"^{^\\^\"a^\\^\":^\\^\"%^b^\\^\"^}^\"";
        let spec = parse(command).unwrap().spec;
        assert_eq!(spec.url, "https://h/a?x=1&y=2");
        assert!(matches!(&spec.body, Body::Json { text } if text == r#"{"a":"%b"}"#));
    }

    #[test]
    fn options_are_mapped() {
        let get = |command: &str| parse(command).unwrap().spec;
        let spec = get("curl -sSLXPUT -uali:ve:li h/x -m2.5 --max-redirs 3 -x http://p:1");
        assert_eq!((&*spec.method, &*spec.url), ("PUT", "h/x"));
        assert!(
            matches!(&spec.auth, Auth::Basic { username, password } if username == "ali" && password == "ve:li")
        );
        assert_eq!(
            (spec.options.timeout_ms, spec.options.max_redirects),
            (2500, 3)
        );
        assert!(matches!(&spec.options.proxy, Proxy::Custom { url } if url == "http://p:1"));

        let spec = get("curl h -d a=1 -d 'b=x+y' --data-urlencode 'c=ş&'");
        assert_eq!(spec.method, "POST");
        let Body::Form { fields } = &spec.body else {
            panic!("form bekleniyordu");
        };
        assert_eq!(fields.len(), 3);
        assert_eq!((&*fields[1].value, &*fields[2].value), ("x y", "ş&"));

        // Form olarak yazılamayan gövde, curl'ün göndereceği haliyle korunur.
        let spec = get(r#"curl h -d '{"a": 1}'"#);
        assert!(matches!(&spec.body, Body::Text { text } if text == r#"{"a": 1}"#));
        assert_eq!(
            header(&spec, "content-type"),
            Some("application/x-www-form-urlencoded")
        );

        assert_eq!(get("curl -G h/?a=1 -d b=2").url, "h/?a=1&b=2");
        assert_eq!(get("curl -I h").method, "HEAD");
        assert!(matches!(get("curl h --json '{}'").body, Body::Json { .. }));
        assert!(matches!(
            get("curl --negotiate -u : h").auth,
            Auth::Kerberos { .. }
        ));
        let spec =
            get(r#"curl h -F 'a=1' -F 'b=@"C:\\x y.txt";type=text/plain' --form-string c=@d"#);
        let Body::Multipart { parts } = &spec.body else {
            panic!("multipart bekleniyordu");
        };
        assert!(matches!(&parts[1].value, PartValue::File { path } if path == r"C:\x y.txt"));
        assert!(matches!(&parts[2].value, PartValue::Text { text } if text == "@d"));
    }

    #[test]
    fn unsupported_options_are_reported_and_errors_are_clear() {
        let notes = parse("curl --ntlm -o x --yeni -Q h -d @f http://a http://b")
            .unwrap()
            .notes;
        assert_eq!(notes.len(), 6, "{notes:?}");
        for command in ["", "wget h", "curl", "curl 'h", "curl -H", "curl h -m x"] {
            assert!(
                matches!(parse(command), Err(ImportError::Curl(_))),
                "{command}"
            );
        }
    }

    #[test]
    fn masked_command_has_no_secrets() {
        let secret = "gi'zli&1";
        let mut spec = RequestSpec::new("POST", "https://u:acik@h/?token=acik".into());
        let field = |key: &str, value: &str| Field {
            enabled: true,
            key: key.into(),
            value: value.into(),
        };
        spec.params = vec![field("q", secret), field("api_key", "acik")];
        spec.headers = vec![field("Authorization", "Bearer acik")];
        spec.auth = Auth::ApiKey {
            name: "k".into(),
            value: "acik".into(),
            placement: ApiKeyPlacement::Query,
        };
        spec.body = Body::Json {
            text: format!("{{\"a\":\"{secret}\"}}"),
        };
        let command = format_masked(spec, &Redactor::new([secret.to_owned()]));
        assert!(
            !command.contains("acik") && !command.contains("zli"),
            "{command}"
        );
        assert!(command.contains(&format!("k={MASK}")), "{command}");
    }

    #[test]
    fn formatted_command_parses_back_to_the_same_request() {
        let mut spec = RequestSpec::new("PATCH", "https://h/a b?x=[1]".into());
        spec.params = vec![
            Field {
                enabled: true,
                key: "ş".into(),
                value: "1&2".into(),
            },
            Field {
                enabled: false,
                key: "kapalı".into(),
                value: "1".into(),
            },
        ];
        spec.headers = vec![Field {
            enabled: true,
            key: "X".into(),
            value: "it's $HOME".into(),
        }];
        spec.auth = Auth::Basic {
            username: "u".into(),
            password: "p'\"\\".into(),
        };
        spec.options.verify_tls = false;
        spec.options.extra_ca_path = Some("/a b.pem".into());
        let bodies = [
            Body::Json {
                text: "{\"a\": \"it's\\n\"}\n".into(),
            },
            Body::Form {
                fields: vec![Field {
                    enabled: true,
                    key: "k".into(),
                    value: "ş &".into(),
                }],
            },
            Body::Multipart {
                parts: vec![
                    MultipartPart {
                        enabled: true,
                        key: "t".into(),
                        value: PartValue::Text {
                            text: "@x;y".into(),
                        },
                    },
                    MultipartPart {
                        enabled: true,
                        key: "f".into(),
                        value: PartValue::File {
                            path: r#"C:\a "b";c.txt"#.into(),
                        },
                    },
                ],
            },
            Body::None,
        ];
        for body in bodies {
            spec.body = body;
            let command = format(&spec);
            let parsed = parse(&command).unwrap().spec;
            let mut expected = spec.clone();
            expected.url = full_url(&spec);
            expected.params.clear();
            if matches!(expected.body, Body::Json { .. }) {
                expected.headers.push(Field {
                    enabled: true,
                    key: "Content-Type".into(),
                    value: "application/json".into(),
                });
            }
            assert_eq!(json(&parsed), json(&expected), "{command}");
        }
        assert!(!format(&spec).contains("kapal"));
    }
}
