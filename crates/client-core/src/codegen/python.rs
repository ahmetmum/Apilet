use super::{
    Content, HeaderText, Request, escape_block, file_name, is_block, short_string, string,
};
use crate::language::text;
use crate::request::PartValue;

/// Üç yöntemin ortak kısmı: önce yazılan atamalar ve çağrının bağımsız değişkenleri.
struct Parts {
    setup: Vec<String>,
    arguments: Vec<String>,
}

fn bytes(text: &str) -> String {
    let literal = if is_block(text) {
        format!("\"\"\"{}\"\"\"", escape_block(text))
    } else {
        short_string(text)
    };
    format!("{literal}.encode(\"utf-8\")")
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
                "\"Basic \" + base64.b64encode({}.encode(\"utf-8\")).decode()",
                string(pair)
            ),
        };
        lines.push(format!("    {}: {value},", string(name)));
    }
    if lines.is_empty() {
        return Vec::new();
    }
    lines.insert(0, "headers = {".into());
    lines.push("}".into());
    lines
}

fn pairs(fields: &[(String, String)]) -> String {
    let lines: String = fields
        .iter()
        .map(|(name, value)| format!("    ({}, {}),\n", string(name), short_string(value)))
        .collect();
    format!("[\n{lines}]")
}

fn parts(request: &Request, body_name: &str) -> Parts {
    let mut setup = vec![format!("url = {}", string(&request.url))];
    let mut arguments = vec![string(&request.method), "url".into()];
    let headers = headers(request);
    if !headers.is_empty() {
        setup.extend(headers);
        arguments.push("headers=headers".into());
    }
    match &request.content {
        Content::None => {}
        Content::Text { text, .. } => {
            setup.push(format!("body = {}", bytes(text)));
            arguments.push(format!("{body_name}=body"));
        }
        Content::Form(fields) => {
            setup.push(format!("body = urlencode({})", pairs(fields)));
            arguments.push(format!("{body_name}=body"));
        }
        Content::Multipart(items) => {
            setup.push("files = [".into());
            for (name, value) in items {
                let value = match value {
                    PartValue::Text { text } => format!("(None, {})", short_string(text)),
                    PartValue::File { path } => {
                        format!(
                            "({}, open({}, \"rb\"))",
                            string(file_name(path)),
                            string(path)
                        )
                    }
                };
                setup.push(format!("    ({}, {value}),", string(name)));
            }
            setup.push("]".into());
            arguments.push("files=files".into());
        }
    }
    Parts { setup, arguments }
}

fn imports(request: &Request, own: &[&str]) -> Vec<String> {
    let mut lines = Vec::new();
    if request.has_basic() {
        lines.push("import base64".to_owned());
    }
    lines.extend(own.iter().map(|line| (*line).to_owned()));
    if matches!(request.content, Content::Form(_)) {
        lines.push("from urllib.parse import urlencode".into());
    }
    lines
}

fn call(target: &str, arguments: &[String], indent: &str) -> String {
    let lines: String = arguments
        .iter()
        .map(|argument| format!("{indent}    {argument},\n"))
        .collect();
    format!("{indent}{target}(\n{lines}{indent})")
}

fn program(
    request: &Request,
    imports: Vec<String>,
    setup: Vec<String>,
    run: Vec<String>,
) -> String {
    let mut lines = request.comments("#");
    lines.extend(imports);
    lines.push(String::new());
    lines.extend(setup);
    lines.push(String::new());
    lines.extend(run);
    lines.join("\n") + "\n"
}

fn timeout(request: &Request) -> String {
    if request.timeout_ms == 0 {
        "None".into()
    } else {
        request.seconds()
    }
}

pub(super) fn requests(request: Request) -> String {
    let Parts {
        mut setup,
        mut arguments,
    } = parts(&request, "data");
    let mut own = vec!["import requests"];
    if request.kerberos {
        own.push(text(
            "from requests_negotiate_sspi import HttpNegotiateAuth  # Windows; Linux: requests-gssapi",
            "from requests_negotiate_sspi import HttpNegotiateAuth  # Windows; on Linux: requests-gssapi",
        ));
        arguments.push("auth=HttpNegotiateAuth()".into());
    }
    if request.timeout_ms > 0 {
        arguments.push(format!("timeout={}", request.seconds()));
    }
    let limit = match request.max_redirects {
        None => {
            arguments.push("allow_redirects=False".into());
            None
        }
        Some(limit) => Some(limit).filter(|limit| *limit != 10),
    };
    if let Some(proxy) = &request.proxy {
        let address = string(&proxy.url);
        arguments.push(format!(
            "proxies={{\"http\": {address}, \"https\": {address}}}"
        ));
    }
    if !request.verify_tls {
        arguments.push("verify=False".into());
    } else if let Some(path) = &request.ca_path {
        arguments.push(format!("verify={}", string(path)));
    }
    let mut target = "requests.request";
    if request.no_proxy || limit.is_some() {
        target = "session.request";
        setup.push("session = requests.Session()".into());
        if request.no_proxy {
            setup.push("session.trust_env = False".into());
        }
        if let Some(limit) = limit {
            setup.push(format!("session.max_redirects = {limit}"));
        }
    }
    let run = vec![
        format!("response = {}", call(target, &arguments, "")),
        "print(response.status_code)".into(),
        "print(response.text)".into(),
    ];
    program(&request, imports(&request, &own), setup, run)
}

/// CA dosyası için `ssl` bağlamı kurar; doğrulama kapalıysa gerek yoktur.
fn ssl_context(request: &Request, setup: &mut Vec<String>) -> bool {
    match &request.ca_path {
        Some(path) if request.verify_tls => {
            setup.push("context = ssl.create_default_context()".into());
            setup.push(format!("context.load_verify_locations({})", string(path)));
            true
        }
        _ => false,
    }
}

pub(super) fn httpx(mut request: Request) -> String {
    request.note_kerberos();
    let Parts {
        mut setup,
        arguments,
    } = parts(&request, "content");
    let mut own = vec!["import httpx"];
    let mut options = vec![format!("timeout={}", timeout(&request))];
    if let Some(limit) = request.max_redirects {
        options.push("follow_redirects=True".into());
        options.push(format!("max_redirects={limit}"));
    }
    if ssl_context(&request, &mut setup) {
        own.insert(0, "import ssl");
        options.push("verify=context".into());
    }
    if !request.verify_tls {
        options.push("verify=False".into());
    }
    if request.no_proxy {
        options.push("trust_env=False".into());
    }
    if let Some(proxy) = &request.proxy {
        options.push(format!("proxy={}", string(&proxy.url)));
    }
    let run = vec![
        format!("with httpx.Client({}) as client:", options.join(", ")),
        format!(
            "    response = {}",
            call("client.request", &arguments, "    ").trim_start()
        ),
        "print(response.status_code)".into(),
        "print(response.text)".into(),
    ];
    program(&request, imports(&request, &own), setup, run)
}

pub(super) fn aiohttp(mut request: Request) -> String {
    request.note_kerberos();
    let Parts {
        mut setup,
        mut arguments,
    } = parts(&request, "data");
    // `aiohttp` adresi yeniden kodlamasın.
    arguments[1] = "URL(url, encoded=True)".into();
    let mut own = vec!["import asyncio"];
    if ssl_context(&request, &mut setup) {
        own.push("import ssl");
        arguments.push("ssl=context".into());
    }
    own.extend(["", "import aiohttp", "from yarl import URL"]);
    if !request.verify_tls {
        arguments.push("ssl=False".into());
    }
    match request.max_redirects {
        None => arguments.push("allow_redirects=False".into()),
        Some(limit) if limit != 10 => arguments.push(format!("max_redirects={limit}")),
        Some(_) => {}
    }
    if let Some(proxy) = &request.proxy {
        arguments.push(format!("proxy={}", string(&proxy.url)));
    }
    let mut run = vec!["async def main():".to_owned()];
    if let Content::Multipart(items) = &request.content {
        let start = setup.iter().position(|line| line == "files = [");
        setup.truncate(start.unwrap_or(setup.len()));
        run.push("    form = aiohttp.FormData(default_to_multipart=True)".into());
        for (name, value) in items {
            let name = string(name);
            run.push(match value {
                PartValue::Text { text } => {
                    format!("    form.add_field({name}, {})", short_string(text))
                }
                PartValue::File { path } => format!(
                    "    form.add_field({name}, open({}, \"rb\"), filename={})",
                    string(path),
                    string(file_name(path))
                ),
            });
        }
        for argument in &mut arguments {
            if argument == "files=files" {
                *argument = "data=form".into();
            }
        }
    }
    run.push(format!(
        "    timeout = aiohttp.ClientTimeout(total={})",
        timeout(&request)
    ));
    let trust = if request.no_proxy {
        ""
    } else {
        ", trust_env=True"
    };
    run.push(format!(
        "    async with aiohttp.ClientSession(timeout=timeout{trust}) as session:"
    ));
    run.push(format!(
        "        async with {} as response:",
        call("session.request", &arguments, "        ").trim_start()
    ));
    run.push("            print(response.status)".into());
    run.push("            print(await response.text())".into());
    run.push(String::new());
    run.push(String::new());
    run.push("asyncio.run(main())".into());
    setup.push(String::new());
    program(&request, imports(&request, &own), setup, run)
}
