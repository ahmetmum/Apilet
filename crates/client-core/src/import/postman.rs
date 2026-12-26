//! Postman Collection v2.1 (ve aynı yapıdaki v2.0).

use crate::language::text;
use crate::tr;
use std::collections::HashMap;

use serde_json::Value;

use super::{
    Imported, ImportedFolder, ImportedRequest, ImportedVariable, Notes, array, has_header, name_or,
    plain, variable_name,
};
use crate::request::{ApiKeyPlacement, Auth, Body, Field, MultipartPart, PartValue, RequestSpec};
use crate::template::references;

pub(super) fn convert(root: &Value) -> Imported {
    let mut converter = Converter::default();
    let name = name_or(
        root["info"]["name"].as_str(),
        text("Postman koleksiyonu", "Postman collection"),
    );
    let folder = converter.folder(root, &name, &name, &Auth::None);
    let mut variables: Vec<ImportedVariable> = Vec::new();
    for item in array(root, "variable") {
        let key = item["key"].as_str().or(item["id"].as_str());
        let Some(key) = key.filter(|key| !key.trim().is_empty()) else {
            continue;
        };
        if item["disabled"] == true {
            converter.notes.add(tr!(
                "Kapalı değişken aktarılmadı: {key}",
                "Disabled variable was not imported: {key}"
            ));
            continue;
        }
        // Aynı ad yinelenirse Postman gibi sonuncusu geçerlidir.
        variables.retain(|variable| variable.key != key.trim());
        variables.push(ImportedVariable {
            key: key.trim().to_owned(),
            value: plain(&item["value"]),
            secret: item["type"] == "secret",
        });
    }
    if converter.descriptions > 0 {
        converter.notes.add(tr!(
            "{} açıklama metni aktarılmadı",
            "Descriptions not imported: {}",
            converter.descriptions
        ));
    }
    if converter.examples > 0 {
        converter.notes.add(tr!(
            "{} kayıtlı örnek yanıt aktarılmadı",
            "Saved example responses not imported: {}",
            converter.examples
        ));
    }
    let mut imported = Imported {
        root: folder,
        variables,
        notes: Vec::new(),
    };
    let names = converter.clean_names(&mut imported);
    imported.rename_variables(&names);
    imported.notes = converter.notes.0;
    imported
}

#[derive(Default)]
struct Converter {
    notes: Notes,
    descriptions: usize,
    examples: usize,
}

impl Converter {
    fn folder(
        &mut self,
        value: &Value,
        name: &str,
        path: &str,
        inherited: &Auth,
    ) -> ImportedFolder {
        self.unknown(
            value,
            path,
            &[
                "info",
                "item",
                "name",
                "id",
                "_postman_id",
                "uid",
                "description",
                "auth",
                "event",
                "variable",
                "_postman_isSubFolder",
            ],
        );
        self.common(value, path);
        self.describe(&value["info"]);
        // Koleksiyonun kendi değişkenleri ayrıca aktarılır.
        if value["info"].is_null() && !array(value, "variable").is_empty() {
            self.notes.add(tr!(
                "{path}: klasöre özel değişkenler aktarılmadı",
                "{path}: folder variables were not imported"
            ));
        }
        let auth = self.auth(&value["auth"], path, inherited);
        let mut folder = ImportedFolder {
            name: name.to_owned(),
            ..ImportedFolder::default()
        };
        for item in array(value, "item") {
            let name = name_or(item["name"].as_str(), text("Adsız", "Untitled"));
            let path = format!("{path} / {name}");
            if item["item"].is_array() {
                folder.folders.push(self.folder(item, &name, &path, &auth));
            } else {
                let spec = self.request(item, &path, &auth);
                folder.requests.push(ImportedRequest {
                    name,
                    spec,
                    docs: None,
                });
            }
        }
        folder
    }

    /// Script'ler, açıklamalar ve Postman'e özgü davranış ayarları.
    fn common(&mut self, value: &Value, path: &str) {
        self.describe(value);
        for event in array(value, "event") {
            let script = &event["script"];
            let empty = match &script["exec"] {
                Value::Array(lines) => lines.iter().all(|line| plain(line).trim().is_empty()),
                other => plain(other).trim().is_empty(),
            };
            if empty && script["src"].is_null() {
                continue;
            }
            let kind = match event["listen"].as_str() {
                Some("prerequest") => text("ön istek", "pre-request"),
                Some("test") => "test",
                _ => "bilinmeyen",
            };
            self.notes.add(tr!(
                "{path}: {kind} script'i aktarılmadı, script desteklenmiyor",
                "{path}: the {kind} script was not imported; scripts are not supported"
            ));
        }
    }

    fn describe(&mut self, value: &Value) {
        let text = match &value["description"] {
            Value::Object(description) => description.get("content").map(plain),
            other => Some(plain(other)),
        };
        if text.is_some_and(|text| !text.trim().is_empty()) {
            self.descriptions += 1;
        }
    }

    /// Tanınmayan alanları adıyla bildirir.
    fn unknown(&mut self, value: &Value, path: &str, known: &[&str]) {
        for (key, content) in value.as_object().into_iter().flatten() {
            let empty = match content {
                Value::Null | Value::Bool(false) => true,
                Value::Object(fields) => fields.is_empty(),
                Value::Array(items) => items.is_empty(),
                _ => false,
            };
            if known.contains(&key.as_str()) || empty {
                continue;
            }
            match (key.as_str(), content) {
                ("protocolProfileBehavior", Value::Object(settings)) => {
                    for setting in settings.keys() {
                        self.notes.add(tr!(
                            "{path}: \"{setting}\" ayarı aktarılmadı",
                            "{path}: setting \"{setting}\" was not imported"
                        ));
                    }
                }
                _ => self.notes.add(tr!(
                    "{path}: \"{key}\" alanı desteklenmiyor",
                    "{path}: field \"{key}\" is not supported"
                )),
            }
        }
    }

    fn request(&mut self, item: &Value, path: &str, inherited: &Auth) -> RequestSpec {
        self.unknown(
            item,
            path,
            &[
                "name",
                "id",
                "uid",
                "_postman_id",
                "description",
                "event",
                "request",
                "response",
            ],
        );
        self.common(item, path);
        self.examples += array(item, "response").len();
        let request = &item["request"];
        // Kısa biçim: istek yalnızca bir adrestir.
        if let Some(url) = request.as_str() {
            let mut spec = RequestSpec::new("GET", url.to_owned());
            spec.auth = inherited.clone();
            return spec;
        }
        self.unknown(
            request,
            path,
            &["url", "method", "header", "body", "auth", "description"],
        );
        self.describe(request);
        let method = name_or(request["method"].as_str(), "GET");
        let mut spec = RequestSpec::new(&method, String::new());
        self.url(&mut spec, &request["url"], path);
        match &request["header"] {
            Value::Array(headers) => {
                spec.headers = headers.iter().map(|header| self.field(header)).collect();
            }
            // Eski biçim: satır satır metin.
            Value::String(text) => {
                spec.headers = text
                    .lines()
                    .filter_map(|line| line.split_once(':'))
                    .map(|(key, value)| Field {
                        enabled: true,
                        key: key.trim().into(),
                        value: value.trim().into(),
                    })
                    .collect();
            }
            _ => {}
        }
        spec.auth = self.auth(&request["auth"], path, inherited);
        self.body(&mut spec, &request["body"], path);
        spec
    }

    fn field(&mut self, value: &Value) -> Field {
        self.describe(value);
        Field {
            enabled: value["disabled"] != true,
            key: plain(&value["key"]),
            value: plain(&value["value"]),
        }
    }

    fn url(&mut self, spec: &mut RequestSpec, url: &Value, path: &str) {
        if let Some(text) = url.as_str() {
            text.clone_into(&mut spec.url);
            return;
        }
        let joined = |key: &str, separator: &str| match &url[key] {
            Value::Array(parts) => parts
                .iter()
                .map(|part| plain(part.get("value").unwrap_or(part)))
                .collect::<Vec<_>>()
                .join(separator),
            other => plain(other),
        };
        let query: Vec<_> = array(url, "query").iter().map(|q| self.field(q)).collect();
        match url["raw"].as_str().filter(|raw| !raw.trim().is_empty()) {
            // Açık parametreler `raw` içinde, sunucuya gideceği yazımla zaten vardır.
            Some(raw) => {
                raw.clone_into(&mut spec.url);
                spec.params = query.into_iter().filter(|field| !field.enabled).collect();
            }
            None => {
                let protocol = joined("protocol", "");
                if !protocol.is_empty() {
                    spec.url = format!("{protocol}://");
                }
                spec.url += &joined("host", ".");
                let port = joined("port", "");
                if !port.is_empty() {
                    spec.url += &format!(":{port}");
                }
                let segments = joined("path", "/");
                if !segments.is_empty() {
                    spec.url += &format!("/{}", segments.trim_start_matches('/'));
                }
                spec.params = query;
            }
        }
        self.path_variables(spec, array(url, "variable"), path);
    }

    /// `/:id` parçalarını değeriyle, değeri yoksa `{{id}}` ile değiştirir.
    fn path_variables(&mut self, spec: &mut RequestSpec, variables: &[Value], path: &str) {
        let end = spec.url.find(['?', '#']).unwrap_or(spec.url.len());
        let (address, rest) = spec.url.split_at(end);
        let start = address.find("://").map_or(0, |at| at + 3);
        let mut segments: Vec<String> = address[start..].split('/').map(str::to_owned).collect();
        // İlk parça host'tur; oradaki `:` porttur.
        for segment in segments.iter_mut().skip(1) {
            let Some(name) = segment.strip_prefix(':').filter(|name| !name.is_empty()) else {
                continue;
            };
            let name = name.to_owned();
            let value = variables.iter().find(|variable| variable["key"] == *name);
            let value = value.map(|variable| plain(&variable["value"]));
            *segment = value.filter(|value| !value.is_empty()).unwrap_or_else(|| {
                self.notes.add(tr!(
                    "{path}: \":{name}\" yol değişkeninin değeri yok; {{{{{0}}}}} tanımlanmalı",
                    "{path}: path variable \":{name}\" has no value; {{{{{0}}}}} must be defined",
                    variable_name(&name)
                ));
                format!("{{{{{}}}}}", variable_name(&name))
            });
        }
        spec.url = format!("{}{}{rest}", &address[..start], segments.join("/"));
    }

    fn auth(&mut self, auth: &Value, path: &str, inherited: &Auth) -> Auth {
        let Some(kind) = auth["type"].as_str() else {
            return inherited.clone();
        };
        // v2.1'de anahtar-değer listesi, v2.0'da doğrudan nesne.
        let get = |key: &str| match &auth[kind] {
            Value::Array(items) => items
                .iter()
                .find(|item| item["key"] == key)
                .map(|item| plain(&item["value"]))
                .unwrap_or_default(),
            fields => plain(&fields[key]),
        };
        match kind {
            "noauth" => Auth::None,
            "basic" => Auth::Basic {
                username: get("username"),
                password: get("password"),
            },
            "bearer" => Auth::Bearer {
                token: get("token"),
            },
            "apikey" => Auth::ApiKey {
                name: get("key"),
                value: get("value"),
                placement: if get("in") == "query" {
                    ApiKeyPlacement::Query
                } else {
                    ApiKeyPlacement::Header
                },
            },
            "oauth2" if !get("accessToken").is_empty() => {
                self.notes.add(tr!(
                    "{path}: OAuth 2.0 token'ı Bearer olarak aktarıldı; yenileme desteklenmiyor", "{path}: the OAuth 2.0 token was imported as Bearer; refreshing is not supported"
                ));
                Auth::Bearer {
                    token: get("accessToken"),
                }
            }
            _ => {
                self.notes.add(tr!(
                    "{path}: \"{kind}\" kimlik doğrulaması desteklenmiyor",
                    "{path}: authentication \"{kind}\" is not supported"
                ));
                Auth::None
            }
        }
    }

    fn body(&mut self, spec: &mut RequestSpec, body: &Value, path: &str) {
        let Some(mode) = body["mode"].as_str() else {
            return;
        };
        if body["disabled"] == true {
            self.notes.add(tr!(
                "{path}: kapalı gövde aktarılmadı",
                "{path}: the disabled body was not imported"
            ));
            return;
        }
        match mode {
            "raw" => {
                let text = plain(&body["raw"]);
                if text.is_empty() {
                    return;
                }
                let language = body["options"]["raw"]["language"].as_str();
                let kind = match language {
                    Some("json") => Some("application/json"),
                    Some("xml") => Some("application/xml"),
                    Some("html") => Some("text/html"),
                    Some("javascript") => Some("application/javascript"),
                    _ => None,
                };
                let json_header = spec.headers.iter().any(|header| {
                    header.enabled
                        && header.key.eq_ignore_ascii_case("content-type")
                        && header.value.contains("json")
                });
                if language == Some("json") || json_header {
                    spec.body = Body::Json { text };
                    return;
                }
                if let Some(kind) = kind
                    && !has_header(spec, "content-type")
                {
                    spec.headers.push(Field {
                        enabled: true,
                        key: "Content-Type".into(),
                        value: kind.into(),
                    });
                }
                spec.body = Body::Text { text };
            }
            "urlencoded" => {
                let fields = array(body, mode).iter().map(|field| self.field(field));
                spec.body = Body::Form {
                    fields: fields.collect(),
                };
            }
            "formdata" => {
                let mut parts = Vec::new();
                for item in array(body, mode) {
                    let field = self.field(item);
                    if !item["contentType"].is_null() {
                        self.notes.add(tr!(
                            "{path}: \"{}\" parçasının içerik türü aktarılmadı",
                            "{path}: the content type of part \"{}\" was not imported",
                            field.key
                        ));
                    }
                    let values = if item["type"] == "file" {
                        let paths = match &item["src"] {
                            Value::Array(paths) if !paths.is_empty() => {
                                paths.iter().map(plain).collect()
                            }
                            Value::Array(_) => vec![String::new()],
                            path => vec![plain(path)],
                        };
                        let files = paths.into_iter().map(|path| PartValue::File { path });
                        files.collect()
                    } else {
                        vec![PartValue::Text { text: field.value }]
                    };
                    parts.extend(values.into_iter().map(|value| MultipartPart {
                        enabled: field.enabled,
                        key: field.key.clone(),
                        value,
                    }));
                }
                spec.body = Body::Multipart { parts };
            }
            "graphql" => {
                let graphql = &body["graphql"];
                let variables = &graphql["variables"];
                let variables = match variables.as_str().map(str::trim) {
                    Some("") => Value::Null,
                    Some(text) => serde_json::from_str(text).unwrap_or_else(|_| {
                        self.notes.add(tr!(
                            "{path}: GraphQL değişkenleri geçerli JSON değil",
                            "{path}: the GraphQL variables are not valid JSON"
                        ));
                        Value::Null
                    }),
                    None => variables.clone(),
                };
                let text =
                    serde_json::json!({"query": plain(&graphql["query"]), "variables": variables});
                spec.body = Body::Json {
                    text: serde_json::to_string_pretty(&text).unwrap_or_default(),
                };
            }
            _ => self.notes.add(tr!(
                "{path}: \"{mode}\" gövde türü desteklenmiyor",
                "{path}: body type \"{mode}\" is not supported"
            )),
        }
    }

    /// Apilet'te geçersiz olan değişken adlarının yeni karşılıkları.
    fn clean_names(&mut self, imported: &mut Imported) -> HashMap<String, String> {
        let mut used: Vec<String> = imported.variables.iter().map(|v| v.key.clone()).collect();
        for variable in &imported.variables {
            used.extend(references(&variable.value));
        }
        imported.root.each_request(&mut |request| {
            used.extend(crate::template::spec_references(&mut request.spec))
        });
        used.sort();
        used.dedup();
        let mut names = HashMap::new();
        for name in &used {
            if name.starts_with('$') {
                self.notes.add(tr!(
                    "Postman'in hazır değişkeni desteklenmiyor: {{{{{name}}}}}",
                    "Postman's built-in variable is not supported: {{{{{name}}}}}"
                ));
                continue;
            }
            let clean = variable_name(name);
            if clean == *name {
                continue;
            }
            let mut unique = clean.clone();
            let mut number = 2;
            while used.contains(&unique) || names.values().any(|taken| *taken == unique) {
                unique = format!("{clean}{number}");
                number += 1;
            }
            self.notes.add(tr!(
                "\"{name}\" değişkeninin adı \"{unique}\" olarak değişti",
                "Variable \"{name}\" was renamed to \"{unique}\""
            ));
            names.insert(name.clone(), unique);
        }
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::parse;

    const COLLECTION: &str = r#"{
      "info": {"name": "Ekip", "description": "metin", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"},
      "auth": {"type": "bearer", "bearer": [{"key": "token", "value": "{{jeton}}"}]},
      "event": [{"listen": "prerequest", "script": {"exec": ["pm.environment.set('a', 1)"]}},
                {"listen": "test", "script": {"exec": [""]}}],
      "variable": [{"key": "taban adres", "value": "http://h"}, {"key": "jeton", "value": "x", "type": "secret"}],
      "item": [
        {"name": "Klasör", "auth": {"type": "basic", "basic": [{"key": "username", "value": "u"}, {"key": "password", "value": "p"}]},
         "item": [
          {"name": "Bir", "request": {"method": "POST",
            "header": [{"key": "A", "value": "1"}, {"key": "B", "value": "2", "disabled": true}],
            "url": {"raw": "{{taban adres}}/kisi/:id/:ek?q=a%20b", "host": ["{{taban adres}}"],
              "query": [{"key": "q", "value": "a%20b"}, {"key": "z", "value": "9", "disabled": true}],
              "variable": [{"key": "id", "value": "7"}]},
            "body": {"mode": "raw", "raw": "{\"g\": \"{{$guid}}\"}", "options": {"raw": {"language": "json"}}}},
           "event": [{"listen": "test", "script": {"exec": ["pm.test()"]}}],
           "response": [{}, {}],
           "protocolProfileBehavior": {"strictSSL": false}},
          {"name": "İki", "request": {"url": "http://h/2", "auth": {"type": "noauth"}, "certificate": {"key": "x"},
            "body": {"mode": "formdata", "formdata": [{"key": "d", "type": "file", "src": ["/a", "/b"]}, {"key": "t", "value": "1"}]}}}
        ]},
        {"name": "Üç", "request": "http://h/3"},
        {"name": "Dört", "request": {"method": "PUT", "auth": {"type": "awsv4", "awsv4": []}, "url": {"protocol": "https", "host": ["a", "b"], "port": "81", "path": ["x", "y"], "query": [{"key": "k", "value": "v"}]},
          "body": {"mode": "graphql", "graphql": {"query": "{a}", "variables": "{\"n\": 1}"}}}},
        {"name": "Beş", "request": {"url": "http://h/5", "header": "X: 1\nY: 2", "body": {"mode": "raw", "raw": "<a/>", "options": {"raw": {"language": "xml"}}}}},
        {"name": "Altı", "request": {"url": "http://h/6", "body": {"mode": "file", "file": {"src": "/x"}}}}
      ]
    }"#;

    #[test]
    fn collection_is_converted() {
        let imported = parse(COLLECTION, None).unwrap();
        assert_eq!(
            (&*imported.root.name, imported.request_count()),
            ("Ekip", 6)
        );
        let folder = &imported.root.folders[0];
        let one = &folder.requests[0].spec;
        assert_eq!(one.url, "{{taban_adres}}/kisi/7/{{ek}}?q=a%20b");
        assert_eq!(one.params.len(), 1);
        assert!(!one.params[0].enabled && !one.headers[1].enabled);
        assert!(matches!(&one.auth, Auth::Basic { username, .. } if username == "u"));
        assert!(matches!(&one.body, Body::Json { text } if text.contains("$guid")));
        // İçe aktarılan dosya SSL doğrulamasını kapatamaz.
        assert!(one.options.verify_tls);

        let two = &folder.requests[1].spec;
        assert_eq!(two.method, "GET");
        assert!(matches!(two.auth, Auth::None));
        assert!(matches!(&two.body, Body::Multipart { parts } if parts.len() == 3));

        let root = &imported.root.requests;
        assert!(matches!(&root[0].spec.auth, Auth::Bearer { token } if token == "{{jeton}}"));
        assert_eq!(root[1].spec.url, "https://a.b:81/x/y");
        assert_eq!(root[1].spec.params[0].value, "v");
        let Body::Json { text } = &root[1].spec.body else {
            panic!("GraphQL JSON olmalı");
        };
        let graphql: Value = serde_json::from_str(text).unwrap();
        assert_eq!(graphql["variables"]["n"], 1);
        assert_eq!(root[2].spec.headers.len(), 3);
        assert_eq!(root[2].spec.headers[2].value, "application/xml");

        assert_eq!(imported.variables[0].key, "taban_adres");
        assert!(imported.variables[1].secret);
    }

    #[test]
    fn everything_unsupported_is_reported() {
        let notes = parse(COLLECTION, None).unwrap().notes;
        for expected in [
            "Ekip: ön istek script'i",
            "Ekip / Klasör / Bir: test script'i",
            "\"strictSSL\"",
            "2 kayıtlı örnek yanıt",
            "1 açıklama",
            "{{$guid}}",
            "\"certificate\"",
            "\"awsv4\"",
            "\"file\" gövde türü",
            "\":ek\"",
            "taban_adres",
        ] {
            let found = notes.iter().filter(|note| note.contains(expected)).count();
            assert_eq!(found, 1, "{expected}: {notes:#?}");
        }
        // Boş script bildirilmez.
        assert!(!notes.iter().any(|note| note.starts_with("Ekip: test")));
    }
}
