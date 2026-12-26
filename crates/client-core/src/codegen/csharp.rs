use url::Url;

use super::{
    Content, HeaderText, ProxyAddress, Request, concatenated, encode_form, file_name, indented,
    is_block, string,
};
use crate::request::PartValue;

/// C# 11 ham metni JSON'u kaçışsız gösterir. Çok satırlı düz metin birleştirilir:
/// ham metnin satır sonu, kaynak dosyanınkine göre değişir.
fn literal(text: &str, json: bool) -> String {
    let mut longest = 0;
    let mut current = 0;
    for letter in text.chars() {
        current = if letter == '"' { current + 1 } else { 0 };
        longest = longest.max(current);
    }
    let quotes = "\"".repeat(3.max(longest + 1));
    if json && is_block(text) {
        return format!("{quotes}\n{}\n    {quotes}", indented(text, "    "));
    }
    let single = text.contains('"')
        && !text.contains('\\')
        && !text.chars().any(char::is_control)
        && !text.contains(['\u{2028}', '\u{2029}'])
        && !text.starts_with('"')
        && !text.ends_with('"');
    if json && single {
        return format!("{quotes}{text}{quotes}");
    }
    concatenated(text, "    ")
}

fn value(value: &HeaderText) -> String {
    match value {
        HeaderText::Plain(value) => string(value),
        HeaderText::Basic(pair) => format!(
            "\"Basic \" + Convert.ToBase64String(Encoding.UTF8.GetBytes({}))",
            string(pair)
        ),
    }
}

/// .NET'in gövdeye ait saydığı header'lar isteğe eklenemez.
fn is_content_header(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("content-") || matches!(&*name, "allow" | "expires" | "last-modified")
}

fn method(name: &str) -> String {
    match name {
        "GET" => "HttpMethod.Get".into(),
        "POST" => "HttpMethod.Post".into(),
        "PUT" => "HttpMethod.Put".into(),
        "PATCH" => "HttpMethod.Patch".into(),
        "DELETE" => "HttpMethod.Delete".into(),
        "HEAD" => "HttpMethod.Head".into(),
        "OPTIONS" => "HttpMethod.Options".into(),
        name => format!("new HttpMethod({})", string(name)),
    }
}

/// `HttpContent` değişkenini kuran satırlar.
fn content(request: &Request) -> Vec<String> {
    let media_type = request.content_type.as_deref().unwrap_or_default();
    let typed = |text: String| {
        vec![format!(
            "using var content = new StringContent({text}, MediaTypeHeaderValue.Parse({}));",
            string(media_type)
        )]
    };
    match &request.content {
        Content::None => Vec::new(),
        Content::Text { text, json } => typed(literal(text, *json)),
        Content::Form(fields) if media_type == "application/x-www-form-urlencoded" => {
            let mut lines = vec![
                "using var content = new FormUrlEncodedContent(new KeyValuePair<string, string>[]"
                    .to_owned(),
                "{".into(),
            ];
            for (name, value) in fields {
                lines.push(format!("    new({}, {}),", string(name), string(value)));
            }
            lines.push("});".into());
            lines
        }
        Content::Form(fields) => typed(string(&encode_form(fields))),
        Content::Multipart(parts) => {
            let mut lines = vec!["using var content = new MultipartFormDataContent();".to_owned()];
            for (name, value) in parts {
                // Tırnaksız ad ASP.NET dışındaki bazı sunucularda okunmaz.
                let name = string(&format!("\"{name}\""));
                lines.push(match value {
                    PartValue::Text { text } => {
                        format!("content.Add(new StringContent({}), {name});", string(text))
                    }
                    PartValue::File { path } => format!(
                        "content.Add(new StreamContent(File.OpenRead({})), {name}, {});",
                        string(path),
                        string(file_name(path))
                    ),
                });
            }
            lines
        }
    }
}

fn web_proxy(proxy: &ProxyAddress) -> String {
    let address = format!("{}://{}:{}", proxy.scheme, proxy.host, proxy.port);
    let login = if proxy.username.is_empty() {
        String::new()
    } else {
        format!(
            " {{ Credentials = new NetworkCredential({}, {}) }}",
            string(&proxy.username),
            string(&proxy.password)
        )
    };
    format!("new WebProxy({}){login}", string(&address))
}

/// Yalnızca Negotiate; NTLM'e açık olan `UseDefaultCredentials` kullanılmaz.
fn kerberos(request: &Request) -> String {
    let origin = Url::parse(&request.url)
        .map(|url| url.origin().ascii_serialization())
        .unwrap_or_else(|_| request.url.clone());
    format!(
        "new CredentialCache {{ {{ new Uri({}), \"Negotiate\", CredentialCache.DefaultNetworkCredentials }} }}",
        string(&origin)
    )
}

fn timeout(request: &Request) -> String {
    if request.timeout_ms == 0 {
        "Timeout.InfiniteTimeSpan".into()
    } else {
        format!("TimeSpan.FromSeconds({})", request.seconds())
    }
}

/// `HttpClientHandler` ayarları; yönlendirmeyi Flurl kendisi yönetir.
fn handler(request: &Request, redirects: bool) -> Vec<(&'static str, String)> {
    let mut settings = Vec::new();
    if redirects {
        match request.max_redirects {
            None | Some(0) => settings.push(("AllowAutoRedirect", "false".into())),
            Some(limit) => settings.push(("MaxAutomaticRedirections", limit.to_string())),
        }
    }
    if request.no_proxy {
        settings.push(("UseProxy", "false".into()));
    }
    if let Some(proxy) = &request.proxy {
        settings.push(("Proxy", web_proxy(proxy)));
    }
    if !request.verify_tls {
        settings.push((
            "ServerCertificateCustomValidationCallback",
            "HttpClientHandler.DangerousAcceptAnyServerCertificateValidator".into(),
        ));
    }
    if request.kerberos {
        settings.push(("Credentials", kerberos(request)));
    }
    settings
}

fn program(request: &Request, own: &[&str], body: Vec<String>) -> String {
    let mut usings = Vec::new();
    if request.kerberos || request.proxy.is_some() {
        usings.push("using System.Net;".to_owned());
    }
    if body
        .iter()
        .any(|line| line.contains("MediaTypeHeaderValue"))
    {
        usings.push("using System.Net.Http.Headers;".into());
    }
    if request.has_basic() {
        usings.push("using System.Text;".into());
    }
    usings.extend(own.iter().map(|name| format!("using {name};")));
    let mut lines = request.comments("//");
    if !usings.is_empty() {
        lines.extend(usings);
        lines.push(String::new());
    }
    lines.extend(body);
    lines.join("\n") + "\n"
}

pub(super) fn http_client(mut request: Request) -> String {
    request.note_ca();
    let mut lines = vec![
        "using var handler = new HttpClientHandler".to_owned(),
        "{".into(),
    ];
    for (name, value) in handler(&request, true) {
        lines.push(format!("    {name} = {value},"));
    }
    lines.push("};".into());
    lines.push(format!(
        "using var client = new HttpClient(handler) {{ Timeout = {} }};",
        timeout(&request)
    ));
    lines.push(format!(
        "using var request = new HttpRequestMessage({}, {});",
        method(&request.method),
        string(&request.url)
    ));
    let content = content(&request);
    let has_content = !content.is_empty();
    if has_content {
        lines.extend(content);
        lines.push("request.Content = content;".into());
    }
    for (name, text) in &request.headers {
        let owner = match (is_content_header(name), has_content) {
            (false, _) => "request.Headers",
            (true, true) => "content.Headers",
            (true, false) => continue,
        };
        lines.push(format!(
            "{owner}.TryAddWithoutValidation({}, {});",
            string(name),
            value(text)
        ));
    }
    lines.extend(
        [
            "",
            "using var response = await client.SendAsync(request);",
            "Console.WriteLine((int)response.StatusCode);",
            "Console.WriteLine(await response.Content.ReadAsStringAsync());",
        ]
        .map(str::to_owned),
    );
    program(&request, &[], lines)
}

pub(super) fn flurl(mut request: Request) -> String {
    request.note_ca();
    let settings = handler(&request, false);
    let mut lines = vec!["// dotnet add package Flurl.Http".to_owned()];
    let start = if settings.is_empty() {
        string(&request.url)
    } else {
        lines.push("using var client = new FlurlClientBuilder()".into());
        lines.push("    .ConfigureInnerHandler(handler =>".into());
        lines.push("    {".into());
        for (name, value) in settings {
            lines.push(format!("        handler.{name} = {value};"));
        }
        lines.push("    })".into());
        lines.push("    .Build();".into());
        format!("client.Request({})", string(&request.url))
    };
    let content = content(&request);
    let argument = if content.is_empty() { "" } else { ", content" };
    lines.extend(content);
    lines.push(format!("using var response = await {start}"));
    for (name, text) in &request.headers {
        lines.push(format!(
            "    .WithHeader({}, {})",
            string(name),
            value(text)
        ));
    }
    lines.push(format!("    .WithTimeout({})", timeout(&request)));
    match request.max_redirects {
        None => lines.push("    .WithAutoRedirect(false)".into()),
        Some(limit) if limit != 10 => lines.push(format!(
            "    .WithSettings(settings => settings.Redirects.MaxAutoRedirects = {limit})"
        )),
        Some(_) => {}
    }
    lines.push("    .AllowAnyHttpStatus()".into());
    lines.push(format!(
        "    .SendAsync({}{argument});",
        method(&request.method)
    ));
    lines.push("Console.WriteLine(response.StatusCode);".into());
    lines.push("Console.WriteLine(await response.GetStringAsync());".into());
    let usings: &[&str] = if start.starts_with("client.") {
        &["Flurl.Http", "Flurl.Http.Configuration"]
    } else {
        &["Flurl.Http"]
    };
    program(&request, usings, lines)
}

pub(super) fn rest_sharp(mut request: Request) -> String {
    request.note_ca();
    const METHODS: [(&str, &str); 7] = [
        ("GET", "Get"),
        ("POST", "Post"),
        ("PUT", "Put"),
        ("PATCH", "Patch"),
        ("DELETE", "Delete"),
        ("HEAD", "Head"),
        ("OPTIONS", "Options"),
    ];
    let method = METHODS
        .iter()
        .find(|(name, _)| *name == request.method)
        .map(|(_, member)| *member);
    if method.is_none() {
        let name = super::comment(&request.method);
        request.note(crate::tr!(
            "RestSharp {name} yöntemini desteklemez; yerine GET yazıldı.",
            "RestSharp does not support the {name} method; GET was written instead."
        ));
    }
    // RestSharp parametreli içerik türünü kabul etmez; `charset=utf-8` kendisi ekler.
    let full_type = request.content_type.take().unwrap_or_default();
    let (media_type, parameters) = full_type.split_once(';').unwrap_or((&full_type, ""));
    let parameters = parameters.trim().to_ascii_lowercase().replace('"', "");
    if !matches!(&*parameters, "" | "charset=utf-8") {
        let full_type = super::comment(&full_type);
        request.note(crate::tr!(
            "RestSharp içerik türünün parametrelerini desteklemez; istenen: {full_type}",
            "RestSharp does not support content type parameters; requested: {full_type}"
        ));
    }
    let media_type = string(media_type.trim());
    let mut lines = vec![
        "// dotnet add package RestSharp".to_owned(),
        format!(
            "var options = new RestClientOptions({})",
            string(&request.url)
        ),
        "{".into(),
        format!("    Timeout = {},", timeout(&request)),
    ];
    match request.max_redirects {
        None | Some(0) => lines.push("    FollowRedirects = false,".into()),
        Some(limit) => lines.push(format!("    MaxRedirects = {limit},")),
    }
    if request.no_proxy {
        lines.push("    Proxy = new System.Net.WebProxy(),".into());
    }
    if let Some(proxy) = &request.proxy {
        lines.push(format!("    Proxy = {},", web_proxy(proxy)));
    }
    if !request.verify_tls {
        lines.push("    RemoteCertificateValidationCallback = (_, _, _, _) => true,".into());
    }
    if request.kerberos {
        lines.push(format!("    Credentials = {},", kerberos(&request)));
    }
    lines.push("};".into());
    lines.push("using var client = new RestClient(options);".into());
    lines.push(format!(
        "var request = new RestRequest(\"\", Method.{});",
        method.unwrap_or("Get")
    ));
    for (name, text) in &request.headers {
        lines.push(format!(
            "request.AddHeader({}, {});",
            string(name),
            value(text)
        ));
    }
    match &request.content {
        Content::None => {}
        Content::Text { text, json } => lines.push(format!(
            "request.AddStringBody({}, (ContentType){media_type});",
            literal(text, *json)
        )),
        Content::Form(fields) => lines.push(format!(
            "request.AddStringBody({}, (ContentType){media_type});",
            string(&encode_form(fields))
        )),
        Content::Multipart(parts) => {
            lines.push("request.AlwaysMultipartFormData = true;".into());
            for (name, value) in parts {
                let name = string(name);
                lines.push(match value {
                    PartValue::Text { text } => {
                        format!("request.AddParameter({name}, {});", string(text))
                    }
                    PartValue::File { path } => {
                        format!("request.AddFile({name}, {});", string(path))
                    }
                });
            }
        }
    }
    lines.extend(
        [
            "",
            "var response = await client.ExecuteAsync(request);",
            "Console.WriteLine((int)response.StatusCode);",
            "Console.WriteLine(response.Content);",
        ]
        .map(str::to_owned),
    );
    program(&request, &["RestSharp"], lines)
}
