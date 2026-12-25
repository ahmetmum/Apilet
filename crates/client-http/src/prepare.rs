use client_core::language::text;
use client_core::tr;
use std::path::PathBuf;

use bytes::Bytes;
use client_auth::{Credential, simple_credential};
use client_core::request::{Auth, Body, Field, PartValue, RequestSpec};
use http::header::{CONTENT_LENGTH, CONTENT_TYPE, TRANSFER_ENCODING};
use http::{HeaderMap, HeaderName, HeaderValue, Method};
use url::Url;

use crate::{HopBody, HopPart, HttpError};

/// Gönderilmeye hazır istek. Kimlik bilgisi, zincirde bırakılabilsin diye ayrı durur.
pub(crate) struct Prepared {
    pub method: Method,
    pub url: Url,
    pub headers: HeaderMap,
    pub body: HopBody,
    pub credential: PreparedCredential,
    /// URL'ye eklenen API key'in adı; konsolda maskelenir.
    pub secret_query: Option<String>,
    pub follow_redirects: bool,
    pub max_redirects: u32,
}

pub(crate) enum PreparedCredential {
    None,
    Header(HeaderName, HeaderValue),
    Kerberos { spn: Option<String>, delegate: bool },
}

pub(crate) fn prepare(spec: RequestSpec) -> Result<Prepared, HttpError> {
    let method = Method::from_bytes(spec.method.trim().as_bytes())
        .map_err(|_| invalid(text("Method geçersiz", "Invalid method")))?;
    let mut url = parse_url(&spec.url)?;
    let mut auth = spec.auth;
    if let Some(from_url) = take_userinfo(&mut url)
        && matches!(auth, Auth::None)
    {
        auth = from_url;
    }
    append_query(&mut url, active(&spec.params));

    let mut headers = HeaderMap::new();
    for field in active(&spec.headers) {
        let (name, value) = header(&field.key, &field.value)?;
        if name == CONTENT_LENGTH || name == TRANSFER_ENCODING {
            return Err(invalid(tr!(
                "{} otomatik hesaplanır; header listesinden kaldırın",
                "{} is calculated automatically; remove it from the header list",
                field.key.trim()
            )));
        }
        headers.append(name, value);
    }

    let (body, content_type) = prepare_body(spec.body);
    if matches!(body, HopBody::Multipart(_)) {
        // Sınır (boundary) değerini motor üretir.
        headers.remove(CONTENT_TYPE);
    } else if let Some(content_type) = content_type {
        headers
            .entry(CONTENT_TYPE)
            .or_insert(HeaderValue::from_static(content_type));
    }

    let mut secret_query = None;
    let credential = match auth {
        Auth::Kerberos { spn, delegate } => PreparedCredential::Kerberos {
            spn: spn
                .map(|spn| spn.trim().to_owned())
                .filter(|spn| !spn.is_empty()),
            delegate,
        },
        auth => match simple_credential(&auth) {
            None => PreparedCredential::None,
            Some(Credential::Header { name, value }) => {
                let (name, mut value) = header(&name, &value)?;
                value.set_sensitive(true);
                PreparedCredential::Header(name, value)
            }
            Some(Credential::Query { name, value }) => {
                if name.is_empty() {
                    return Err(invalid(text(
                        "API key adı boş",
                        "The API key name is empty",
                    )));
                }
                url.query_pairs_mut().append_pair(&name, &value);
                secret_query = Some(name);
                PreparedCredential::None
            }
        },
    };

    Ok(Prepared {
        method,
        url,
        headers,
        body,
        credential,
        secret_query,
        follow_redirects: spec.options.follow_redirects,
        max_redirects: spec.options.max_redirects,
    })
}

fn invalid(message: impl Into<String>) -> HttpError {
    HttpError::InvalidRequest(message.into())
}

fn active(fields: &[Field]) -> impl Iterator<Item = &Field> {
    fields
        .iter()
        .filter(|field| field.enabled && !field.key.trim().is_empty())
}

/// Şema yazılmamışsa `http://` varsayar; `localhost:5000/x` böylece çalışır.
fn parse_url(text: &str) -> Result<Url, HttpError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(invalid(client_core::language::text(
            "URL boş",
            "The URL is empty",
        )));
    }
    let url = if text.contains("://") {
        Url::parse(text)
    } else {
        Url::parse(&format!("http://{text}"))
    }
    .map_err(|error| invalid(tr!("URL geçersiz: {error}", "Invalid URL: {error}")))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(invalid(client_core::language::text(
            "Yalnızca http ve https adresleri desteklenir",
            "Only http and https addresses are supported",
        )));
    }
    Ok(url)
}

/// `kullanici:parola@` kısmını URL'den çıkarır ki ekranda ve zincirde görünmesin.
fn take_userinfo(url: &mut Url) -> Option<Auth> {
    if url.username().is_empty() && url.password().is_none() {
        return None;
    }
    let decode = |text: &str| {
        // Tek alanlı form çözümü yüzde kodlamasını açar; `+` işareti korunur.
        let text = format!("={}", text.replace('+', "%2B"));
        url::form_urlencoded::parse(text.as_bytes())
            .next()
            .map(|(_, value)| value.into_owned())
            .unwrap_or_default()
    };
    let auth = Auth::Basic {
        username: decode(url.username()),
        password: decode(url.password().unwrap_or_default()),
    };
    strip_userinfo(url);
    Some(auth)
}

pub(crate) fn strip_userinfo(url: &mut Url) {
    // http(s) adreslerinde host bulunduğu için bu çağrılar başarısız olmaz.
    let _ = url.set_username("");
    let _ = url.set_password(None);
}

fn append_query<'a>(url: &mut Url, fields: impl Iterator<Item = &'a Field>) {
    let mut fields = fields.peekable();
    if fields.peek().is_some() {
        url.query_pairs_mut()
            .extend_pairs(fields.map(|field| (field.key.trim(), &field.value)));
    }
}

fn header(name: &str, value: &str) -> Result<(HeaderName, HeaderValue), HttpError> {
    let name = name.trim();
    let parsed = HeaderName::from_bytes(name.as_bytes()).map_err(|_| {
        invalid(tr!(
            "Header adı geçersiz: \"{name}\"",
            "Invalid header name: \"{name}\""
        ))
    })?;
    let value = HeaderValue::from_bytes(value.trim().as_bytes()).map_err(|_| {
        invalid(tr!(
            "{name} header'ının değeri geçersiz karakter içeriyor",
            "The value of header {name} contains an invalid character"
        ))
    })?;
    Ok((parsed, value))
}

fn prepare_body(body: Body) -> (HopBody, Option<&'static str>) {
    match body {
        Body::None => (HopBody::Empty, None),
        Body::Json { text } => (HopBody::Bytes(text.into()), Some("application/json")),
        Body::Text { text } => (
            HopBody::Bytes(text.into()),
            Some("text/plain; charset=utf-8"),
        ),
        Body::Form { fields } => {
            let encoded = url::form_urlencoded::Serializer::new(String::new())
                .extend_pairs(active(&fields).map(|field| (&field.key, &field.value)))
                .finish();
            (
                HopBody::Bytes(Bytes::from(encoded)),
                Some("application/x-www-form-urlencoded"),
            )
        }
        Body::Multipart { parts } => {
            let parts = parts
                .into_iter()
                .filter(|part| part.enabled && !part.key.trim().is_empty())
                .map(|part| match part.value {
                    PartValue::Text { text } => HopPart::Text {
                        name: part.key,
                        value: text,
                    },
                    PartValue::File { path } => HopPart::File {
                        name: part.key,
                        path: PathBuf::from(path),
                    },
                })
                .collect();
            (HopBody::Multipart(parts), None)
        }
    }
}
