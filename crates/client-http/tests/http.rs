mod support;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use client_auth::{AuthError, NegotiateContext, NegotiateProvider, NegotiateTarget};
use client_core::console::ConsoleHop;
use client_core::request::*;
use client_core::response::BodyKind;
use client_core::secrets::Redactor;
use client_http::{HttpError, HttpSession};
use support::*;

#[tokio::test]
async fn sends_method_query_headers_and_json() {
    let server = Server::start(|_| {
        reply(
            201,
            &[("Content-Type", "application/json")],
            r#"{"ok":true}"#,
        )
    })
    .await;
    let mut spec = get(format!("{}/a?x=1", server.base));
    spec.method = "PUT".into();
    spec.params = vec![
        field("ad", "ş &"),
        Field {
            enabled: false,
            ..field("kapali", "1")
        },
        field("", "adsiz"),
    ];
    spec.headers = vec![field("X-Deneme", "1"), field("X-Deneme", "2")];
    spec.body = Body::Json {
        text: "{\"a\":1}".into(),
    };
    let session = HttpSession::default();
    let response = session.send("1", spec).await.unwrap();

    assert_eq!((response.status, response.size_bytes), (201, 11));
    assert_eq!(response.status_text, "Created");
    assert_eq!(response.kind, BodyKind::Json);
    assert_eq!(session.formatted_json("1").unwrap(), "{\n  \"ok\": true\n}");
    assert_eq!(session.read_body("1", 0).unwrap().text, r#"{"ok":true}"#);

    let request = &server.received()[0];
    assert_eq!(request.method, "PUT");
    assert_eq!(request.target, "/a?x=1&ad=%C5%9F+%26");
    assert_eq!(request.header("content-type"), Some("application/json"));
    let repeated = request
        .headers
        .iter()
        .filter(|(name, _)| name == "x-deneme");
    assert_eq!(repeated.count(), 2);
    assert_eq!(request.text(), "{\"a\":1}");
}

#[tokio::test]
async fn sends_form_and_multipart() {
    let server = Server::start(|_| reply(200, &[], "")).await;
    let session = HttpSession::default();
    let mut spec = get(&server.base);
    spec.method = "POST".into();
    spec.body = Body::Form {
        fields: vec![field("a", "1 2"), field("b", "ş")],
    };
    let response = session.send("1", spec.clone()).await.unwrap();
    assert_eq!(response.kind, BodyKind::Empty);

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("veri.txt");
    std::fs::write(&path, "dosya içeriği").unwrap();
    let part = |key: &str, value| MultipartPart {
        enabled: true,
        key: key.into(),
        value,
    };
    spec.headers = vec![field("Content-Type", "multipart/form-data")];
    spec.body = Body::Multipart {
        parts: vec![
            part("alan", PartValue::Text { text: "x".into() }),
            part(
                "belge",
                PartValue::File {
                    path: path.to_string_lossy().into(),
                },
            ),
        ],
    };
    session.send("2", spec.clone()).await.unwrap();

    let received = server.received();
    assert_eq!(received[0].text(), "a=1+2&b=%C5%9F");
    let content_type = received[1].header("content-type").unwrap();
    assert!(content_type.starts_with("multipart/form-data; boundary="));
    let body = received[1].text();
    assert!(body.contains("name=\"alan\"") && body.contains("filename=\"veri.txt\""));
    assert!(body.contains("dosya içeriği"));

    std::fs::remove_file(&path).unwrap();
    let error = session.send("3", spec).await.unwrap_err();
    assert!(matches!(error, HttpError::InvalidRequest(_)), "{error}");
}

#[tokio::test]
async fn times_out() {
    let server = Server::start(|_| Reply::Hang).await;
    let mut spec = get(&server.base);
    spec.options.timeout_ms = 150;
    let started = Instant::now();
    let error = HttpSession::default().send("1", spec).await.unwrap_err();
    assert!(matches!(error, HttpError::Timeout(150)));
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[tokio::test]
async fn timeout_covers_a_stalled_body() {
    let server =
        Server::start(|_| Reply::Now(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nabc".into()))
            .await;
    let mut spec = get(&server.base);
    spec.options.timeout_ms = 200;
    let error = HttpSession::default().send("1", spec).await.unwrap_err();
    assert!(matches!(error, HttpError::Timeout(_)));
}

#[tokio::test]
async fn cancels_only_the_named_request() {
    let server = Server::start(|_| Reply::Hang).await;
    let session = Arc::new(HttpSession::default());
    let (sender, spec) = (session.clone(), get(&server.base));
    let task = tokio::spawn(async move { sender.send("1", spec).await });
    while server.received().is_empty() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    session.cancel("baska");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!task.is_finished());
    session.cancel("1");
    let error = task.await.unwrap().unwrap_err();
    assert!(matches!(error, HttpError::Cancelled));
}

#[tokio::test]
async fn records_redirects_and_rewrites_the_method() {
    let server = Server::start(|request| match request.target.as_str() {
        "/307" => reply(307, &[("Location", "/303")], ""),
        "/303" => reply(303, &[("Location", "son?a=1")], ""),
        _ => reply(200, &[], "bitti"),
    })
    .await;
    let mut spec = get(format!("{}/307", server.base));
    spec.method = "POST".into();
    spec.body = Body::Text {
        text: "veri".into(),
    };
    spec.auth = Auth::Bearer { token: "t".into() };
    let response = HttpSession::default().send("1", spec).await.unwrap();

    let hops: Vec<_> = response
        .redirects
        .iter()
        .map(|hop| (hop.status, hop.method.as_str(), hop.credentials_dropped))
        .collect();
    assert_eq!(hops, [(307, "POST", false), (303, "POST", false)]);
    assert_eq!(response.final_url, format!("{}/son?a=1", server.base));

    let received = server.received();
    assert_eq!(
        (received[1].method.as_str(), received[1].text()),
        ("POST", "veri".into())
    );
    assert_eq!(
        (received[2].method.as_str(), received[2].text()),
        ("GET", String::new())
    );
    assert_eq!(received[2].header("content-type"), None);
    // Aynı origin'de kimlik bilgisi korunur.
    assert_eq!(received[2].header("authorization"), Some("Bearer t"));
}

/// `first` -> `other` -> `first/geri` zinciri.
async fn cross_origin_chain(auth: Auth) -> (Vec<Received>, Vec<Received>) {
    let back = Arc::new(Mutex::new(String::new()));
    let location = back.clone();
    let other =
        Server::start(move |_| reply(307, &[("Location", location.lock().unwrap().as_str())], ""))
            .await;
    let away = other.base.replace("http://", "http://gomulu:parola@");
    let first = Server::start(move |request| match request.target.split('?').next() {
        Some("/geri") => reply(200, &[], ""),
        _ => reply(307, &[("Location", &away)], ""),
    })
    .await;
    *back.lock().unwrap() = format!("{}/geri", first.base);

    let mut spec = get(&first.base);
    spec.auth = auth;
    spec.headers = vec![
        field("Cookie", "oturum=1"),
        field("X-Auth-Token", "gizli"),
        field("Proxy-Authorization", "gizli"),
        field("X-Normal", "kalir"),
    ];
    let response = HttpSession::new(Arc::new(FakeNegotiate::kerberos()))
        .send("1", spec)
        .await
        .unwrap();
    assert!(response.redirects[0].credentials_dropped);
    assert!(!format!("{response:?}").contains("parola"));
    (first.received(), other.received())
}

#[tokio::test]
async fn credentials_never_cross_origins() {
    let api_key = |placement| Auth::ApiKey {
        name: "X-Ozel".into(),
        value: "gizli".into(),
        placement,
    };
    for auth in [
        Auth::Basic {
            username: "u".into(),
            password: "gizli".into(),
        },
        Auth::Bearer {
            token: "gizli".into(),
        },
        api_key(ApiKeyPlacement::Header),
        api_key(ApiKeyPlacement::Query),
        Auth::Kerberos {
            spn: None,
            delegate: false,
        },
    ] {
        let in_query = matches!(
            &auth,
            Auth::ApiKey {
                placement: ApiKeyPlacement::Query,
                ..
            }
        );
        let in_custom = matches!(
            &auth,
            Auth::ApiKey {
                placement: ApiKeyPlacement::Header,
                ..
            }
        );
        let (first, other) = cross_origin_chain(auth).await;
        // İlk istek kimlik bilgisini gerçekten taşıdı.
        assert!(if in_query {
            first[0].target.contains("X-Ozel=gizli")
        } else if in_custom {
            first[0].header("x-ozel").is_some()
        } else {
            first[0].header("authorization").is_some()
        });
        // Ne diğer origin'e ne de geri dönüşte ilk origin'e taşındı.
        for request in [&other[0], &first[1]] {
            for name in [
                "authorization",
                "cookie",
                "x-auth-token",
                "proxy-authorization",
                "x-ozel",
            ] {
                assert_eq!(request.header(name), None, "{name}");
            }
            assert!(!request.target.contains("gizli"));
            assert_eq!(request.header("x-normal"), Some("kalir"));
        }
    }
}

#[tokio::test]
async fn redirect_limits_and_opt_out() {
    let server = Server::start(|request| match request.target.as_str() {
        "/dosya" => reply(302, &[("Location", "file:///etc/passwd")], ""),
        _ => reply(302, &[("Location", "/")], "govde"),
    })
    .await;
    let session = HttpSession::default();
    let error = session.send("1", get(&server.base)).await.unwrap_err();
    assert!(matches!(error, HttpError::Redirect(_)));
    assert_eq!(server.received().len(), 6);

    let error = session
        .send("2", get(format!("{}/dosya", server.base)))
        .await
        .unwrap_err();
    assert!(matches!(error, HttpError::Redirect(_)));

    let mut spec = get(&server.base);
    spec.options.follow_redirects = false;
    let response = session.send("3", spec).await.unwrap();
    assert_eq!((response.status, response.redirects.len()), (302, 0));
    assert_eq!(session.read_body("3", 0).unwrap().text, "govde");
}

#[tokio::test]
async fn streams_fifty_megabytes_in_small_chunks() {
    const SIZE: usize = 50 * 1024 * 1024;
    let server = Server::start(|_| {
        reply(
            200,
            &[("Content-Type", "application/json")],
            vec![b'7'; SIZE],
        )
    })
    .await;
    let session = HttpSession::default();
    let response = session.send("1", get(&server.base)).await.unwrap();
    assert_eq!(response.size_bytes, SIZE as u64);
    assert_eq!(response.kind, BodyKind::Text);

    let (mut offset, mut total) = (Some(0), 0);
    while let Some(at) = offset {
        let chunk = session.read_body("1", at).unwrap();
        assert!(chunk.text.len() <= 256 * 1024);
        total += chunk.text.len();
        offset = chunk.next_offset;
    }
    assert_eq!(total, SIZE);

    assert!(session.small_body("1").is_none());
    session.close_response("1");
    assert!(matches!(
        session.read_body("1", 0),
        Err(HttpError::ResponseGone)
    ));
}

#[tokio::test]
async fn uses_the_custom_proxy() {
    let proxy = Server::start(|_| reply(200, &[], "vekil")).await;
    let mut spec = get("http://apilet-yok.invalid/yol");
    spec.options.proxy = Proxy::Custom {
        url: proxy.base.clone(),
    };
    let session = HttpSession::default();
    session.send("1", spec).await.unwrap();
    assert_eq!(session.read_body("1", 0).unwrap().text, "vekil");
    assert_eq!(proxy.received()[0].target, "http://apilet-yok.invalid/yol");
}

#[tokio::test]
async fn extra_ca_is_needed_and_enough_for_a_private_server() {
    use tokio_rustls::rustls;

    let ca_key = rcgen::KeyPair::generate().unwrap();
    let mut ca = rcgen::CertificateParams::default();
    ca.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca.distinguished_name
        .push(rcgen::DnType::CommonName, "Apilet Test CA");
    let ca_certificate = ca.self_signed(&ca_key).unwrap();
    let issuer = rcgen::Issuer::new(ca, ca_key);
    let key = rcgen::KeyPair::generate().unwrap();
    let certificate = rcgen::CertificateParams::new(vec!["localhost".to_owned()])
        .unwrap()
        .signed_by(&key, &issuer)
        .unwrap();

    // Yerel test sunucusu için ring yeterli; aws-lc derlemesi gerektirmez.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![certificate.der().clone()],
            rustls::pki_types::PrivateKeyDer::Pkcs8(key.serialize_der().into()),
        )
        .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            if let Ok(stream) = acceptor.accept(stream).await {
                let handler = Arc::new(|_: &Received| reply(200, &[], "tls"));
                tokio::spawn(serve(stream, handler, Arc::default()));
            }
        }
    });

    let session = HttpSession::default();
    let mut spec = get(format!("https://localhost:{port}/"));
    let error = session.send("1", spec.clone()).await.unwrap_err();
    assert!(matches!(error, HttpError::Tls(_)), "{error:?}");
    // Hata güvenilmeyen kökten gelmeli, el sıkışma uyumsuzluğundan değil.
    #[cfg(windows)]
    assert!(error.to_string().contains("-2146762487"), "{error}");

    // Doğrulama kapalıyken güvenilmeyen kök ve uyuşmayan ad kabul edilir.
    for host in ["localhost", "127.0.0.1"] {
        let mut unverified = get(format!("https://{host}:{port}/"));
        unverified.options.verify_tls = false;
        let response = session.send("insecure", unverified).await.unwrap();
        assert_eq!(response.status, 200, "{host}");
    }
    // Ayar yalnızca o isteği etkiler; açık kalan bağlantı ona verilmez.
    let error = session.send("1", spec.clone()).await.unwrap_err();
    assert!(matches!(error, HttpError::Tls(_)), "{error:?}");

    let folder = tempfile::tempdir().unwrap();
    for (name, data) in [
        ("ca.pem", ca_certificate.pem().into_bytes()),
        ("ca.der", ca_certificate.der().to_vec()),
    ] {
        let path = folder.path().join(name);
        std::fs::write(&path, data).unwrap();
        spec.options.extra_ca_path = Some(path.to_string_lossy().into());
        let response = session.send("2", spec.clone()).await.unwrap();
        assert_eq!(response.status, 200, "{name}");
        let console = session.console();
        let timings = &console.last().unwrap().hops[0].timings;
        assert!(
            timings.dns_ms.is_some() && timings.connect_ms.is_some(),
            "{timings:?}"
        );
        assert!(timings.tls_ms.is_some_and(|ms| ms > 0.0), "{timings:?}");
    }
}

#[tokio::test]
async fn invalid_input_is_reported_before_sending() {
    let session = HttpSession::default();
    let with_header = |key: &str, value: &str| {
        let mut spec = get("127.0.0.1:1");
        spec.headers = vec![field(key, value)];
        spec
    };
    for spec in [
        get(""),
        get("ftp://a/b"),
        with_header("Geçersiz Ad", "1"),
        with_header("X-A", "satir\nsonu"),
        with_header("Content-Length", "5"),
    ] {
        let error = session.send("1", spec).await.unwrap_err();
        assert!(matches!(error, HttpError::InvalidRequest(_)), "{error}");
    }
}

#[tokio::test]
async fn credentials_in_the_url_become_basic_auth() {
    let server = Server::start(|_| reply(200, &[], "")).await;
    let url = server.base.replace("http://", "http://u%40x:p+1@");
    let response = HttpSession::default().send("1", get(url)).await.unwrap();
    assert!(!response.final_url.contains("p+1"));
    // u@x:p+1
    let expected = Some("Basic dUB4OnArMQ==");
    assert_eq!(server.received()[0].header("authorization"), expected);
}

/// Her adımda sıradaki token'ı döndüren sahte sağlayıcı.
struct FakeNegotiate {
    tokens: Vec<&'static [u8]>,
    spns: Arc<Mutex<Vec<String>>>,
}

impl FakeNegotiate {
    fn new(tokens: Vec<&'static [u8]>) -> Self {
        Self {
            tokens,
            spns: Arc::default(),
        }
    }

    fn kerberos() -> Self {
        Self::new(vec![b"bilet"])
    }
}

struct FakeContext(std::vec::IntoIter<&'static [u8]>);

impl NegotiateProvider for FakeNegotiate {
    fn start(&self, target: &NegotiateTarget) -> Result<Box<dyn NegotiateContext>, AuthError> {
        self.spns.lock().unwrap().push(target.spn.clone());
        Ok(Box::new(FakeContext(self.tokens.clone().into_iter())))
    }
}

impl NegotiateContext for FakeContext {
    fn step(&mut self, _: Option<&[u8]>) -> Result<Vec<u8>, AuthError> {
        Ok(self.0.next().unwrap_or_default().to_vec())
    }
}

fn kerberos(url: &str, spn: Option<&str>) -> RequestSpec {
    let mut spec = get(url);
    spec.auth = Auth::Kerberos {
        spn: spn.map(Into::into),
        delegate: false,
    };
    spec
}

#[tokio::test]
async fn negotiate_continues_until_the_server_accepts() {
    let round = AtomicUsize::new(0);
    let server = Server::start(move |_| match round.fetch_add(1, Ordering::SeqCst) {
        0 => reply(401, &[("WWW-Authenticate", "Negotiate c29ydQ==")], "tekrar"),
        _ => reply(200, &[], "tamam"),
    })
    .await;
    let provider = FakeNegotiate::new(vec![b"bir", b"iki"]);
    let spns = provider.spns.clone();
    let session = HttpSession::new(Arc::new(provider));
    let response = session
        .send("1", kerberos(&server.base, None))
        .await
        .unwrap();
    assert_eq!(response.status, 200);
    let sent: Vec<_> = server
        .received()
        .iter()
        .map(|request| request.header("authorization").unwrap().to_owned())
        .collect();
    assert_eq!(sent, ["Negotiate Ymly", "Negotiate aWtp"]);

    session
        .send("2", kerberos(&server.base, Some("HTTP/ozel")))
        .await
        .unwrap();
    assert_eq!(*spns.lock().unwrap(), ["HTTP/127.0.0.1", "HTTP/ozel"]);
}

#[tokio::test]
async fn ntlm_token_stops_the_request() {
    // İlk token NTLM ise sunucuya hiçbir şey gitmez.
    let server = Server::start(|_| reply(200, &[], "")).await;
    let session = HttpSession::new(Arc::new(FakeNegotiate::new(vec![b"NTLMSSP\0\x01"])));
    let error = session
        .send("1", kerberos(&server.base, None))
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        HttpError::Auth(AuthError::NtlmFallback { .. })
    ));
    assert!(server.received().is_empty());

    // Sunucu görüşme ortasında NTLM'e çekerse ikinci istek gitmez.
    let server =
        Server::start(|_| reply(401, &[("WWW-Authenticate", "Negotiate c29ydQ==")], "")).await;
    let session = HttpSession::new(Arc::new(FakeNegotiate::new(vec![
        b"bilet",
        b"NTLMSSP\0\x03",
    ])));
    let error = session
        .send("1", kerberos(&server.base, None))
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        HttpError::Auth(AuthError::NtlmFallback { .. })
    ));
    assert_eq!(server.received().len(), 1);
}

/// Gerçek SSPI ile: bileti olmayan bir servise istek hiç gitmez.
#[cfg(windows)]
#[tokio::test]
async fn system_negotiate_never_falls_back_to_ntlm() {
    let server = Server::start(|_| reply(200, &[], "")).await;
    let spec = kerberos(&server.base, Some("HTTP/apilet-yok.invalid"));
    let error = HttpSession::default().send("1", spec).await.unwrap_err();
    assert!(matches!(error, HttpError::Auth(_)), "{error}");
    assert!(server.received().is_empty());
}

fn header<'a>(hop: &'a ConsoleHop, name: &str) -> Option<&'a str> {
    let found = hop.request_headers.iter().find(|item| item.name == name);
    found.map(|item| item.value.as_str())
}

#[tokio::test]
async fn console_shows_what_each_hop_really_sent() {
    let server = Server::start(|request| match request.target.split('?').next() {
        Some("/son") => reply(200, &[("Set-Cookie", "oturum=GIZLI")], "bitti"),
        _ => reply(307, &[("Location", "/son?access_token=GIZLI")], ""),
    })
    .await;
    let mut spec = get(&server.base);
    spec.method = "POST".into();
    spec.headers = vec![field("X-Normal", "açık"), field("Cookie", "a=GIZLI")];
    spec.body = Body::Json { text: "{}".into() };
    spec.auth = Auth::ApiKey {
        name: "X-Ozel".into(),
        value: "GIZLI".into(),
        placement: ApiKeyPlacement::Header,
    };
    let session = HttpSession::default();
    session.send("1", spec).await.unwrap();

    let console = session.console();
    let entry = &console[0];
    assert!(entry.started_at > 0 && entry.error.is_none());
    let received = server.received();
    assert_eq!((entry.hops.len(), received.len()), (2, 2));
    for (hop, request) in entry.hops.iter().zip(&received) {
        // Konsoldaki header kümesi, sunucunun aldığıyla birebir aynıdır.
        let sorted = |names: Vec<String>| {
            let mut names = names;
            names.sort();
            names
        };
        assert_eq!(
            sorted(
                hop.request_headers
                    .iter()
                    .map(|item| item.name.clone())
                    .collect()
            ),
            sorted(
                request
                    .headers
                    .iter()
                    .map(|(name, _)| name.clone())
                    .collect()
            )
        );
        for (name, value) in &request.headers {
            if !value.contains("GIZLI") {
                assert_eq!(header(hop, name), Some(value.as_str()));
            }
        }
        assert_eq!(header(hop, "x-ozel"), Some("••••••"));
        assert!(hop.timings.wait_ms.is_some());
        assert_eq!(hop.timings.tls_ms, None);
    }
    assert_eq!(entry.hops[0].status, Some(307));
    assert!(entry.hops[0].timings.connect_ms.is_some() && !entry.hops[0].timings.reused);
    assert!(entry.hops[1].url.ends_with("/son?access_token=••••••"));
    assert!(entry.hops[1].timings.download_ms.is_some());
    assert!(!format!("{console:?}").contains("GIZLI"));

    session.clear_console();
    assert!(session.console().is_empty());
}

#[tokio::test]
async fn console_masks_query_keys_and_keeps_failures() {
    let server = Server::start(|_| Reply::Hang).await;
    let mut spec = get(format!("{}/?a=1", server.base));
    spec.options.timeout_ms = 200;
    spec.auth = Auth::ApiKey {
        name: "ozel".into(),
        value: "GIZLI".into(),
        placement: ApiKeyPlacement::Query,
    };
    let session = HttpSession::default();
    session.send("1", spec).await.unwrap_err();
    session.send("2", get("127.0.0.1:1")).await.unwrap_err();
    let console = session.console();
    let hop = &console[0].hops[0];
    assert!(hop.url.ends_with("/?a=1&ozel=••••••"), "{}", hop.url);
    assert_eq!((hop.status, hop.timings.wait_ms), (None, None));
    assert!(console[0].error.as_ref().unwrap().contains("Zaman aşımı"));
    assert!(console[1].error.is_some());
    assert!(console[1].hops[0].timings.connect_ms.is_none());
}

#[tokio::test]
async fn compressed_bodies_are_decoded() {
    // gzip("merhaba")
    const BODY: &[u8] = &[
        31, 139, 8, 0, 0, 0, 0, 0, 0, 255, 203, 77, 45, 202, 72, 76, 74, 4, 0, 13, 249, 223, 118,
        7, 0, 0, 0,
    ];
    let server = Server::start(|_| reply(200, &[("Content-Encoding", "gzip")], BODY)).await;
    let session = HttpSession::default();
    let result = session.send("1", get(&server.base)).await;
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(session.read_body("1", 0).unwrap().text, "merhaba");
}

#[tokio::test]
async fn responses_of_several_tabs_stay_open() {
    let server = Server::start(|request| reply(200, &[], &request.target)).await;
    let session = HttpSession::default();
    for id in ["1", "2"] {
        let url = format!("{}/{id}", server.base);
        session.send(id, get(url)).await.unwrap();
    }
    assert_eq!(session.read_body("1", 0).unwrap().text, "/1");
    assert_eq!(session.small_body("2").unwrap(), b"/2");
    let kind = session
        .open_stored("3", b"{\"a\":1}".to_vec(), None)
        .unwrap();
    assert_eq!(kind, BodyKind::Json);
    assert_eq!(session.formatted_json("3").unwrap(), "{\n  \"a\": 1\n}");
}

#[tokio::test]
async fn console_masks_the_values_of_secret_variables() {
    let server = Server::start(|request| {
        let location = format!("/son/{}", request.target.len());
        match request.target.starts_with("/son") {
            true => reply(200, &[("X-Yanki", "GIZLI/1")], ""),
            false => reply(302, &[("Location", &location)], ""),
        }
    })
    .await;
    let mut spec = get(format!("{}/GIZLI%2F1?normal=GIZLI%2F1", server.base));
    spec.params = vec![field("ad", "GIZLI/1")];
    spec.headers = vec![field("X-Normal", "a GIZLI/1 b")];
    let session = HttpSession::default();
    let redactor = Redactor::new(["GIZLI/1".to_owned()]);
    session.send_redacted("1", spec, &redactor).await.unwrap();
    assert_eq!(server.received()[0].header("x-normal"), Some("a GIZLI/1 b"));
    let console = session.console();
    assert_eq!(header(&console[0].hops[0], "x-normal"), Some("a •••••• b"));

    session
        .send_redacted(
            "2",
            get("http://GIZLI/1 x"),
            &Redactor::new(["x".to_owned()]),
        )
        .await
        .unwrap_err();
    assert!(!format!("{console:?}").contains("GIZLI"), "{console:?}");
}
