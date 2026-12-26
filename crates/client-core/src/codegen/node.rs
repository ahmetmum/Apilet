use super::{Content, HeaderText, Request, file_name, is_block, short_string, string};
use crate::language::text;
use crate::request::PartValue;

/// Gövdeyi hazırlayan satırlar ve `body` değişkeninin varlığı.
fn body(request: &Request) -> Vec<String> {
    match &request.content {
        Content::None => Vec::new(),
        Content::Text { text, .. } => {
            let literal = if is_block(text) {
                let escaped = text
                    .replace('\\', "\\\\")
                    .replace('`', "\\`")
                    .replace("${", "\\${");
                format!("`{escaped}`")
            } else {
                short_string(text)
            };
            vec![format!("const body = {literal};")]
        }
        Content::Form(fields) => {
            let mut lines = vec!["const body = new URLSearchParams([".to_owned()];
            for (name, value) in fields {
                lines.push(format!("  [{}, {}],", string(name), short_string(value)));
            }
            lines.push("]).toString();".into());
            lines
        }
        Content::Multipart(parts) => {
            let mut lines = vec!["const body = new FormData();".to_owned()];
            for (name, value) in parts {
                let name = string(name);
                lines.push(match value {
                    PartValue::Text { text } => {
                        format!("body.append({name}, {});", short_string(text))
                    }
                    PartValue::File { path } => format!(
                        "body.append({name}, await openAsBlob({}), {});",
                        string(path),
                        string(file_name(path))
                    ),
                });
            }
            lines
        }
    }
}

fn headers(request: &Request) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(value) = &request.content_type {
        lines.push(format!("    \"Content-Type\": {},", short_string(value)));
    }
    for (name, value) in &request.headers {
        let value = match value {
            HeaderText::Plain(value) => short_string(value),
            HeaderText::Basic(pair) => format!(
                "\"Basic \" + Buffer.from({}).toString(\"base64\")",
                string(pair)
            ),
        };
        lines.push(format!("    {}: {value},", string(name)));
    }
    if !lines.is_empty() {
        lines.insert(0, "  headers: {".into());
        lines.push("  },".into());
    }
    lines
}

fn ca(path: &str) -> String {
    format!("[...tls.rootCertificates, readFileSync({})]", string(path))
}

/// `node:` modüllerinin içe aktarma satırları.
fn imports(request: &Request, ca: bool) -> Vec<String> {
    let mut lines = Vec::new();
    let mut files = Vec::new();
    if request.has_files() {
        files.push("openAsBlob");
    }
    if ca {
        files.push("readFileSync");
        lines.push("import tls from \"node:tls\";".to_owned());
    }
    if !files.is_empty() {
        lines.insert(
            0,
            format!("import {{ {} }} from \"node:fs\";", files.join(", ")),
        );
    }
    lines
}

fn program(
    request: &Request,
    imports: Vec<String>,
    call: Vec<String>,
    output: [&str; 2],
) -> String {
    let mut lines = request.comments("//");
    lines.push(
        text(
            "// Node.js 20 ve üzeri; dosyayı .mjs uzantısıyla kaydedin.",
            "// Node.js 20 or later; save the file with the .mjs extension.",
        )
        .into(),
    );
    lines.extend(imports);
    lines.push(String::new());
    let body = body(request);
    if !body.is_empty() {
        lines.extend(body);
        lines.push(String::new());
    }
    lines.extend(call);
    lines.push("});".into());
    lines.extend(output.map(|value| format!("console.log({value});")));
    lines.join("\n") + "\n"
}

fn used_ca(request: &Request) -> Option<&str> {
    request.ca_path.as_deref().filter(|_| request.verify_tls)
}

pub(super) fn fetch(mut request: Request) -> String {
    request.note_kerberos();
    request.note_max_redirects();
    let bodiless = ["GET", "HEAD"]
        .iter()
        .any(|method| request.method.eq_ignore_ascii_case(method));
    if bodiless && !matches!(request.content, Content::None) {
        request.content = Content::None;
        request.content_type = None;
        request.note(text(
            "fetch, GET ve HEAD isteğinde gövde göndermez; gövde koda aktarılmadı.",
            "fetch does not send a body with GET and HEAD; the body is not included.",
        ));
    }
    let ca_path = used_ca(&request).map(ca);
    let mut imports = imports(&request, ca_path.is_some());
    let mut tls = Vec::new();
    if !request.verify_tls {
        tls.push("rejectUnauthorized: false".to_owned());
    }
    if let Some(ca) = ca_path {
        tls.push(format!("ca: {ca}"));
    }
    let tls = tls.join(", ");
    let dispatcher = match &request.proxy {
        Some(proxy) => {
            let tls = if tls.is_empty() {
                String::new()
            } else {
                format!(", requestTls: {{ {tls} }}")
            };
            Some(format!(
                "ProxyAgent({{ uri: {}{tls} }})",
                string(&proxy.url)
            ))
        }
        None if !tls.is_empty() => Some(format!("Agent({{ connect: {{ {tls} }} }})")),
        None => None,
    };
    let mut call = vec![
        format!("const response = await fetch({}, {{", string(&request.url)),
        format!("  method: {},", string(&request.method)),
    ];
    call.extend(headers(&request));
    if !matches!(request.content, Content::None) {
        call.push("  body,".into());
    }
    if request.max_redirects.is_none() {
        call.push("  redirect: \"manual\",".into());
    }
    if request.timeout_ms > 0 {
        call.push(format!(
            "  signal: AbortSignal.timeout({}),",
            request.timeout_ms
        ));
    }
    if let Some(dispatcher) = dispatcher {
        let class = dispatcher.split('(').next().unwrap_or_default();
        let form = if matches!(request.content, Content::Multipart(_)) {
            ", FormData"
        } else {
            ""
        };
        imports.push(format!(
            "import {{ {class}, fetch{form} }} from \"undici\"; // npm install undici"
        ));
        call.push(format!("  dispatcher: new {dispatcher},"));
    }
    program(
        &request,
        imports,
        call,
        ["response.status", "await response.text()"],
    )
}

pub(super) fn axios(mut request: Request) -> String {
    request.note_kerberos();
    let ca_path = used_ca(&request).map(ca);
    let mut imports = imports(&request, ca_path.is_some());
    let mut call = vec![
        "const response = await axios({".to_owned(),
        format!("  method: {},", string(&request.method)),
        format!("  url: {},", string(&request.url)),
    ];
    call.extend(headers(&request));
    match &request.content {
        Content::None => {}
        Content::Multipart(_) => call.push("  data: body,".into()),
        // Düz metin verilirse axios JSON'u yeniden biçimlendirir.
        _ => call.push("  data: Buffer.from(body),".into()),
    }
    call.push(format!("  timeout: {},", request.timeout_ms));
    call.push(format!(
        "  maxRedirects: {},",
        request.max_redirects.unwrap_or(0)
    ));
    if request.no_proxy {
        call.push("  proxy: false,".into());
    }
    if let Some(proxy) = &request.proxy {
        let login = if proxy.username.is_empty() {
            String::new()
        } else {
            format!(
                ", auth: {{ username: {}, password: {} }}",
                string(&proxy.username),
                string(&proxy.password)
            )
        };
        call.push(format!(
            "  proxy: {{ protocol: {}, host: {}, port: {}{login} }},",
            string(&proxy.scheme),
            string(&proxy.host),
            proxy.port
        ));
    }
    let agent = if request.verify_tls {
        ca_path.map(|ca| format!("ca: {ca}"))
    } else {
        Some("rejectUnauthorized: false".into())
    };
    if let Some(agent) = agent {
        imports.push("import https from \"node:https\";".into());
        call.push(format!("  httpsAgent: new https.Agent({{ {agent} }}),"));
    }
    imports.push("import axios from \"axios\"; // npm install axios".into());
    call.push("  responseType: \"text\",".into());
    call.push("  validateStatus: () => true,".into());
    program(
        &request,
        imports,
        call,
        ["response.status", "response.data"],
    )
}

pub(super) fn got(mut request: Request) -> String {
    request.note_kerberos();
    if request.proxy.is_some() {
        request.note(text(
            "Vekil sunucu koda aktarılmadı; got için ek kütüphane (ör. hpagent) gerekir.",
            "The proxy is not included; got needs an extra library for it (e.g. hpagent).",
        ));
    }
    let ca_path = used_ca(&request).map(ca);
    let mut imports = imports(&request, ca_path.is_some());
    imports.push("import got from \"got\"; // npm install got".into());
    let mut call = vec![
        format!("const response = await got({}, {{", string(&request.url)),
        format!("  method: {},", string(&request.method)),
    ];
    call.extend(headers(&request));
    if !matches!(request.content, Content::None) {
        call.push("  body,".into());
        if request.method.eq_ignore_ascii_case("GET") {
            call.push("  allowGetBody: true,".into());
        }
    }
    if request.timeout_ms > 0 {
        call.push(format!("  timeout: {{ request: {} }},", request.timeout_ms));
    }
    match request.max_redirects {
        None => call.push("  followRedirect: false,".into()),
        Some(limit) if limit != 10 => call.push(format!("  maxRedirects: {limit},")),
        Some(_) => {}
    }
    if !request.verify_tls {
        call.push("  https: { rejectUnauthorized: false },".into());
    } else if let Some(ca) = ca_path {
        call.push(format!("  https: {{ certificateAuthority: {ca} }},"));
    }
    call.push("  retry: { limit: 0 },".into());
    call.push("  throwHttpErrors: false,".into());
    program(
        &request,
        imports,
        call,
        ["response.statusCode", "response.body"],
    )
}
