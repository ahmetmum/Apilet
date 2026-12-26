use std::collections::BTreeSet;

use super::{
    Content, HeaderText, Request, concatenated, encode_form, escape_block, file_name, indented,
    is_block, string,
};
use crate::language::text;
use crate::request::PartValue;

/// Üretilen dosyanın satırları ve `import` listesi.
#[derive(Default)]
struct Program {
    imports: BTreeSet<&'static str>,
    lines: Vec<String>,
}

impl Program {
    fn import(&mut self, names: &[&'static str]) {
        self.imports.extend(names);
    }

    fn add(&mut self, line: impl Into<String>) {
        self.lines.push(line.into());
    }

    fn finish(self, request: &Request, library: Option<&str>) -> String {
        let mut lines = request.comments("//");
        lines.push(
            text("// Java 17 ve üzeri", "// Java 17 or later").to_owned()
                + &library.map(|name| format!("; {name}")).unwrap_or_default(),
        );
        lines.extend(self.imports.iter().map(|name| format!("import {name};")));
        lines.push(String::new());
        lines.push("public class Main {".into());
        lines.push("    public static void main(String[] args) throws Exception {".into());
        for line in self.lines {
            if line.is_empty() {
                lines.push(line);
            } else {
                lines.push(format!("        {line}"));
            }
        }
        lines.push("    }".into());
        lines.push("}".into());
        lines.join("\n") + "\n"
    }

    fn header_value(&mut self, value: &HeaderText) -> String {
        match value {
            HeaderText::Plain(value) => string(value),
            HeaderText::Basic(pair) => {
                self.import(&["java.nio.charset.StandardCharsets", "java.util.Base64"]);
                format!(
                    "\"Basic \" + Base64.getEncoder().encodeToString({}.getBytes(StandardCharsets.UTF_8))",
                    string(pair)
                )
            }
        }
    }

    /// Her sertifikayı kabul eden `trustAll` ve `ssl` değişkenleri.
    fn trust_all(&mut self) {
        self.import(&[
            "java.net.Socket",
            "java.security.SecureRandom",
            "java.security.cert.X509Certificate",
            "javax.net.ssl.SSLContext",
            "javax.net.ssl.SSLEngine",
            "javax.net.ssl.TrustManager",
            "javax.net.ssl.X509ExtendedTrustManager",
        ]);
        for line in [
            "X509ExtendedTrustManager trustAll = new X509ExtendedTrustManager() {",
            "    public void checkClientTrusted(X509Certificate[] chain, String type) {}",
            "    public void checkClientTrusted(X509Certificate[] chain, String type, Socket socket) {}",
            "    public void checkClientTrusted(X509Certificate[] chain, String type, SSLEngine engine) {}",
            "    public void checkServerTrusted(X509Certificate[] chain, String type) {}",
            "    public void checkServerTrusted(X509Certificate[] chain, String type, Socket socket) {}",
            "    public void checkServerTrusted(X509Certificate[] chain, String type, SSLEngine engine) {}",
            "    public X509Certificate[] getAcceptedIssuers() { return new X509Certificate[0]; }",
            "};",
            "SSLContext ssl = SSLContext.getInstance(\"TLS\");",
            "ssl.init(null, new TrustManager[] {trustAll}, new SecureRandom());",
        ] {
            self.add(line);
        }
    }

    /// Metin gövdeyi `body` bayt dizisine yazar; başka gövdede `false` döner.
    fn byte_body(&mut self, request: &Request) -> bool {
        let literal = match &request.content {
            Content::Text { text, json } => literal(text, *json),
            Content::Form(fields) => string(&encode_form(fields)),
            Content::None | Content::Multipart(_) => return false,
        };
        self.import(&["java.nio.charset.StandardCharsets"]);
        self.add(format!("String body = {literal};"));
        true
    }
}

fn literal(text: &str, json: bool) -> String {
    // Metin bloğu satır sonundaki boşluğu siler.
    let trimmed = text.split('\n').any(|line| line.ends_with([' ', '\t']));
    if json && is_block(text) && !trimmed {
        let block = indented(&escape_block(text), "            ");
        return format!("\"\"\"\n{block}\"\"\"");
    }
    concatenated(text, "            ")
}

pub(super) fn http_client(mut request: Request) -> String {
    request.note_kerberos();
    request.note_ca();
    request.note_max_redirects();
    request.note_proxy_login();
    const RESTRICTED: [&str; 5] = ["host", "connection", "content-length", "expect", "upgrade"];
    let (blocked, headers): (Vec<_>, Vec<_>) = std::mem::take(&mut request.headers)
        .into_iter()
        .partition(|(name, _)| RESTRICTED.contains(&&*name.to_ascii_lowercase()));
    request.headers = headers;
    for (name, _) in blocked {
        request.note(crate::tr!(
            "Java HttpClient {name} header'ının elle verilmesine izin vermez; koda aktarılmadı.",
            "Java HttpClient does not allow setting the {name} header; it is not included."
        ));
    }

    let mut program = Program::default();
    program.import(&[
        "java.net.URI",
        "java.net.http.HttpClient",
        "java.net.http.HttpRequest",
        "java.net.http.HttpResponse",
    ]);
    if !request.verify_tls {
        program.trust_all();
    }
    program.add("HttpClient client = HttpClient.newBuilder()");
    let redirect = if request.max_redirects.is_some() {
        "NORMAL"
    } else {
        "NEVER"
    };
    program.add(format!(
        "    .followRedirects(HttpClient.Redirect.{redirect})"
    ));
    if request.no_proxy {
        program.add("    .proxy(HttpClient.Builder.NO_PROXY)");
    }
    if let Some(proxy) = &request.proxy {
        program.import(&["java.net.InetSocketAddress", "java.net.ProxySelector"]);
        program.add(format!(
            "    .proxy(ProxySelector.of(new InetSocketAddress({}, {})))",
            string(&proxy.host),
            proxy.port
        ));
    }
    if !request.verify_tls {
        program.add("    .sslContext(ssl)");
    }
    program.add("    .build();");

    let publisher = match &request.content {
        Content::None => "HttpRequest.BodyPublishers.noBody()".to_owned(),
        Content::Multipart(parts) => {
            program.import(&[
                "java.nio.charset.StandardCharsets",
                "java.util.ArrayList",
                "java.util.List",
                "java.util.UUID",
            ]);
            program.add("String boundary = \"apilet-\" + UUID.randomUUID();");
            program.add("List<byte[]> parts = new ArrayList<>();");
            for (name, value) in parts {
                let name = quoted(name);
                match value {
                    PartValue::Text { text } => program.add(format!(
                        "parts.add((\"--\" + boundary + {}).getBytes(StandardCharsets.UTF_8));",
                        string(&format!(
                            "\r\nContent-Disposition: form-data; name={name}\r\n\r\n{text}\r\n"
                        ))
                    )),
                    PartValue::File { path } => {
                        program.import(&["java.nio.file.Files", "java.nio.file.Path"]);
                        program.add(format!(
                            "parts.add((\"--\" + boundary + {}).getBytes(StandardCharsets.UTF_8));",
                            string(&format!(
                                "\r\nContent-Disposition: form-data; name={name}; filename={}\r\nContent-Type: application/octet-stream\r\n\r\n",
                                quoted(file_name(path))
                            ))
                        ));
                        program.add(format!(
                            "parts.add(Files.readAllBytes(Path.of({})));",
                            string(path)
                        ));
                        program.add("parts.add(\"\\r\\n\".getBytes(StandardCharsets.UTF_8));");
                    }
                }
            }
            program.add(
                "parts.add((\"--\" + boundary + \"--\\r\\n\").getBytes(StandardCharsets.UTF_8));",
            );
            "HttpRequest.BodyPublishers.ofByteArrays(parts)".into()
        }
        Content::Text { .. } | Content::Form(_) => {
            program.byte_body(&request);
            "HttpRequest.BodyPublishers.ofString(body, StandardCharsets.UTF_8)".into()
        }
    };
    program.add(format!(
        "HttpRequest request = HttpRequest.newBuilder(URI.create({}))",
        string(&request.url)
    ));
    if let Some(value) = &request.content_type {
        program.add(format!("    .header(\"Content-Type\", {})", string(value)));
    }
    if matches!(request.content, Content::Multipart(_)) {
        program.add("    .header(\"Content-Type\", \"multipart/form-data; boundary=\" + boundary)");
    }
    for (name, value) in &request.headers {
        let value = program.header_value(value);
        program.add(format!("    .header({}, {value})", string(name)));
    }
    if request.timeout_ms > 0 {
        program.import(&["java.time.Duration"]);
        program.add(format!(
            "    .timeout(Duration.ofMillis({}))",
            request.timeout_ms
        ));
    }
    program.add(format!(
        "    .method({}, {publisher})",
        string(&request.method)
    ));
    program.add("    .build();");
    program.add("");
    program.add("HttpResponse<String> response = client.send(request, HttpResponse.BodyHandlers.ofString());");
    program.add("System.out.println(response.statusCode());");
    program.add("System.out.println(response.body());");
    program.finish(&request, None)
}

/// Tarayıcıların `Content-Disposition` yazımı.
fn quoted(name: &str) -> String {
    let name = name
        .replace('"', "%22")
        .replace('\r', "%0D")
        .replace('\n', "%0A");
    format!("\"{name}\"")
}

pub(super) fn ok_http(mut request: Request) -> String {
    request.note_kerberos();
    request.note_ca();
    request.note_max_redirects();
    request.note_proxy_login();
    let bodiless = matches!(&*request.method, "GET" | "HEAD");
    if bodiless && !matches!(request.content, Content::None) {
        request.content = Content::None;
        request.content_type = None;
        request.note(text(
            "OkHttp, GET ve HEAD isteğinde gövde göndermez; gövde koda aktarılmadı.",
            "OkHttp does not send a body with GET and HEAD; the body is not included.",
        ));
    }

    let mut program = Program::default();
    program.import(&[
        "java.time.Duration",
        "okhttp3.OkHttpClient",
        "okhttp3.Request",
        "okhttp3.Response",
    ]);
    if !request.verify_tls {
        program.trust_all();
    }
    program.add("OkHttpClient client = new OkHttpClient.Builder()");
    // Yalnızca toplam süre verilirse 10 saniyelik okuma sınırı geçerli kalır.
    for name in ["callTimeout", "readTimeout"] {
        program.add(format!(
            "    .{name}(Duration.ofMillis({}))",
            request.timeout_ms
        ));
    }
    if request.max_redirects.is_none() {
        program.add("    .followRedirects(false)");
    }
    if request.no_proxy {
        program.import(&["java.net.Proxy"]);
        program.add("    .proxy(Proxy.NO_PROXY)");
    }
    if let Some(proxy) = &request.proxy {
        program.import(&["java.net.InetSocketAddress", "java.net.Proxy"]);
        program.add(format!(
            "    .proxy(new Proxy(Proxy.Type.HTTP, new InetSocketAddress({}, {})))",
            string(&proxy.host),
            proxy.port
        ));
    }
    if !request.verify_tls {
        program.add("    .sslSocketFactory(ssl.getSocketFactory(), trustAll)");
        program.add("    .hostnameVerifier((host, session) -> true)");
    }
    program.add("    .build();");

    let body = match &request.content {
        Content::Multipart(parts) => {
            program.import(&["okhttp3.MultipartBody", "okhttp3.RequestBody"]);
            program.add("RequestBody requestBody = new MultipartBody.Builder()");
            program.add("    .setType(MultipartBody.FORM)");
            for (name, value) in parts {
                let name = string(name);
                match value {
                    PartValue::Text { text } => {
                        program.add(format!("    .addFormDataPart({name}, {})", string(text)));
                    }
                    PartValue::File { path } => {
                        program.import(&["java.io.File", "okhttp3.MediaType"]);
                        program.add(format!(
                            "    .addFormDataPart({name}, {}, RequestBody.create(new File({}), MediaType.parse(\"application/octet-stream\")))",
                            string(file_name(path)),
                            string(path)
                        ));
                    }
                }
            }
            program.add("    .build();");
            "requestBody"
        }
        Content::Text { .. } | Content::Form(_) => {
            program.import(&["okhttp3.MediaType", "okhttp3.RequestBody"]);
            program.byte_body(&request);
            program.add(format!(
                "RequestBody requestBody = RequestBody.create(body.getBytes(StandardCharsets.UTF_8), MediaType.parse({}));",
                string(request.content_type.as_deref().unwrap_or_default())
            ));
            "requestBody"
        }
        // OkHttp bu yöntemlerde gövdesiz isteği kabul etmez.
        Content::None if matches!(&*request.method, "POST" | "PUT" | "PATCH") => {
            program.import(&["okhttp3.RequestBody"]);
            "RequestBody.create(new byte[0])"
        }
        Content::None => "null",
    };
    program.add("Request request = new Request.Builder()");
    program.add(format!("    .url({})", string(&request.url)));
    for (name, value) in &request.headers {
        let value = program.header_value(value);
        program.add(format!("    .header({}, {value})", string(name)));
    }
    program.add(format!("    .method({}, {body})", string(&request.method)));
    program.add("    .build();");
    program.add("");
    program.add("try (Response response = client.newCall(request).execute()) {");
    program.add("    System.out.println(response.code());");
    program.add("    System.out.println(response.body().string());");
    program.add("}");
    program.finish(&request, Some("com.squareup.okhttp3:okhttp"))
}

pub(super) fn apache(mut request: Request) -> String {
    request.note_kerberos();
    request.note_ca();
    request.note_proxy_login();

    let mut program = Program::default();
    program.import(&[
        "org.apache.hc.client5.http.config.RequestConfig",
        "org.apache.hc.client5.http.impl.classic.CloseableHttpClient",
        "org.apache.hc.client5.http.impl.classic.HttpClients",
        "org.apache.hc.core5.http.ClassicHttpRequest",
        "org.apache.hc.core5.http.io.entity.EntityUtils",
        "org.apache.hc.core5.http.io.support.ClassicRequestBuilder",
        "org.apache.hc.core5.util.Timeout",
    ]);
    if !request.verify_tls {
        program.trust_all();
    }
    let entity = match &request.content {
        Content::None => None,
        Content::Multipart(parts) => {
            program.import(&[
                "java.nio.charset.StandardCharsets",
                "org.apache.hc.client5.http.entity.mime.MultipartEntityBuilder",
                "org.apache.hc.core5.http.ContentType",
                "org.apache.hc.core5.http.HttpEntity",
            ]);
            program.add(
                "ContentType plainText = ContentType.create(\"text/plain\", StandardCharsets.UTF_8);",
            );
            program.add("HttpEntity entity = MultipartEntityBuilder.create()");
            for (name, value) in parts {
                let name = string(name);
                match value {
                    PartValue::Text { text } => program.add(format!(
                        "    .addTextBody({name}, {}, plainText)",
                        string(text)
                    )),
                    PartValue::File { path } => {
                        program.import(&["java.io.File"]);
                        program.add(format!(
                            "    .addBinaryBody({name}, new File({}))",
                            string(path)
                        ));
                    }
                }
            }
            program.add("    .build();");
            Some("entity".to_owned())
        }
        Content::Text { .. } | Content::Form(_) => {
            program.import(&[
                "org.apache.hc.core5.http.ContentType",
                "org.apache.hc.core5.http.io.entity.ByteArrayEntity",
            ]);
            program.byte_body(&request);
            Some(format!(
                "new ByteArrayEntity(body.getBytes(StandardCharsets.UTF_8), ContentType.parse({}))",
                string(request.content_type.as_deref().unwrap_or_default())
            ))
        }
    };
    program.add(format!(
        "ClassicHttpRequest request = ClassicRequestBuilder.create({})",
        string(&request.method)
    ));
    program.add(format!("    .setUri({})", string(&request.url)));
    for (name, value) in &request.headers {
        let value = program.header_value(value);
        program.add(format!("    .addHeader({}, {value})", string(name)));
    }
    if let Some(entity) = entity {
        program.add(format!("    .setEntity({entity})"));
    }
    program.add("    .build();");

    program.add("RequestConfig config = RequestConfig.custom()");
    program.add(format!(
        "    .setResponseTimeout(Timeout.ofMilliseconds({}))",
        request.timeout_ms
    ));
    match request.max_redirects {
        None | Some(0) => program.add("    .setRedirectsEnabled(false)"),
        Some(limit) => program.add(format!("    .setMaxRedirects({limit})")),
    }
    program.add("    .build();");
    program.add("");
    program.add("try (CloseableHttpClient client = HttpClients.custom()");
    program.add("        .setDefaultRequestConfig(config)");
    if let Some(proxy) = &request.proxy {
        program.import(&["org.apache.hc.core5.http.HttpHost"]);
        program.add(format!(
            "        .setProxy(new HttpHost({}, {}))",
            string(&proxy.host),
            proxy.port
        ));
    } else if !request.no_proxy {
        program.add("        .useSystemProperties()");
    }
    if !request.verify_tls {
        program.import(&[
            "org.apache.hc.client5.http.impl.io.PoolingHttpClientConnectionManagerBuilder",
            "org.apache.hc.client5.http.ssl.DefaultClientTlsStrategy",
            "org.apache.hc.client5.http.ssl.NoopHostnameVerifier",
        ]);
        program.add(
            "        .setConnectionManager(PoolingHttpClientConnectionManagerBuilder.create()",
        );
        program.add("            .setTlsSocketStrategy(new DefaultClientTlsStrategy(ssl, NoopHostnameVerifier.INSTANCE))");
        program.add("            .build())");
    }
    program.add("        .build()) {");
    program.add("    client.execute(request, response -> {");
    program.add("        System.out.println(response.getCode());");
    program.add("        if (response.getEntity() != null) {");
    program.add("            System.out.println(EntityUtils.toString(response.getEntity()));");
    program.add("        }");
    program.add("        return null;");
    program.add("    });");
    program.add("}");
    program.finish(
        &request,
        Some("org.apache.httpcomponents.client5:httpclient5"),
    )
}
