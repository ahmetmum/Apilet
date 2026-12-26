//! OpenAPI 3.x ve Swagger 2.0.

use crate::language::text;
use crate::tr;
use serde_json::{Map, Value};
use url::Url;

use super::{
    Imported, ImportedFolder, ImportedRequest, ImportedVariable, Notes, array, name_or, plain,
    variable_name,
};
use crate::docs::{FieldDocs, ParameterDocs, ParameterPlace, RequestDocs, ResponseDocs};
use crate::request::{ApiKeyPlacement, Auth, Body, Field, MultipartPart, PartValue, RequestSpec};

const METHODS: [&str; 8] = [
    "get", "post", "put", "patch", "delete", "head", "options", "trace",
];
/// Örnek gövdede üretilecek en çok değer; iç içe şemalar üstel büyüyebilir.
const SAMPLE_BUDGET: u32 = 2_000;
/// Bir gövde için belgelenecek en çok alan.
const MAX_FIELDS: usize = 200;
/// Saklanacak en uzun yanıt örneği (bayt).
const MAX_EXAMPLE: usize = 64 * 1024;
/// İzlenecek iç içe `$ref` sayısı; uzun zincir yığını taşırabilir.
const MAX_REFERENCES: usize = 32;

pub(super) fn convert(root: &Value, source: Option<&Url>) -> Imported {
    let mut converter = Converter {
        root,
        source,
        v2: root["swagger"].is_string(),
        notes: Notes::default(),
        variables: Vec::new(),
        hidden: "readOnly",
    };
    let folder = converter.collection();
    let base_url = converter.base_url();
    let mut variables = vec![ImportedVariable {
        key: "baseUrl".into(),
        value: base_url,
        secret: false,
    }];
    variables.extend(converter.variables);
    Imported {
        root: folder,
        variables,
        notes: converter.notes.0,
    }
}

struct Converter<'a> {
    root: &'a Value,
    source: Option<&'a Url>,
    v2: bool,
    notes: Notes,
    variables: Vec<ImportedVariable>,
    /// Örnekte ve belgede atlanan alanlar: istekte `readOnly`, yanıtta `writeOnly`.
    hidden: &'static str,
}

impl<'a> Converter<'a> {
    fn collection(&mut self) -> ImportedFolder {
        let root = self.root;
        let mut folder = ImportedFolder {
            name: name_or(root["info"]["title"].as_str(), "API"),
            ..ImportedFolder::default()
        };
        // Klasörler belgedeki etiket sırasını izler.
        for tag in array(root, "tags") {
            if let Some(name) = tag["name"].as_str() {
                tag_folder(&mut folder, name);
            }
        }
        for (path, item) in root["paths"].as_object().into_iter().flatten() {
            let item = self.follow(item);
            for method in METHODS {
                let operation = &item[method];
                if operation.is_object() {
                    let request = self.request(path, method, item, operation);
                    let tag = array(operation, "tags").first().and_then(Value::as_str);
                    match tag {
                        Some(tag) => tag_folder(&mut folder, tag).requests.push(request),
                        None => folder.requests.push(request),
                    }
                }
            }
        }
        folder.folders.retain(|folder| !folder.requests.is_empty());
        let described = |value: &Value| !description(value).is_empty();
        if described(&root["info"]) || array(root, "tags").iter().any(described) {
            self.notes.add(text(
                "Belgenin ve etiketlerin genel açıklamaları aktarılmadı",
                "The general descriptions of the document and its tags were not imported",
            ));
        }
        if root["webhooks"].is_object() {
            self.notes.add(text(
                "Webhook tanımları aktarılmadı",
                "Webhook definitions were not imported",
            ));
        }
        folder
    }

    fn base_url(&mut self) -> String {
        let root = self.root;
        if !self.v2 {
            let servers = array(root, "servers");
            if servers.len() > 1 {
                let others: Vec<_> = servers[1..].iter().map(server_url).collect();
                self.notes.add(tr!(
                    "Diğer sunucu adresleri: {}",
                    "Other server addresses: {}",
                    others.join(", ")
                ));
            }
            return self.absolute(&servers.first().map_or_else(String::new, server_url));
        }
        let schemes: Vec<_> = array(root, "schemes")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let from_source = self.source.map(Url::scheme);
        let scheme = from_source
            .filter(|scheme| schemes.is_empty() || schemes.contains(scheme))
            .or_else(|| schemes.contains(&"https").then_some("https"))
            .or(schemes.first().copied())
            .unwrap_or("http");
        let path = root["basePath"].as_str().unwrap_or_default();
        match root["host"].as_str().filter(|host| !host.is_empty()) {
            Some(host) => self.absolute(&format!("{scheme}://{host}{path}")),
            None => self.absolute(path),
        }
    }

    /// Göreli sunucu adresini belgenin alındığı adrese göre tamamlar.
    fn absolute(&mut self, url: &str) -> String {
        let absolute = if url.contains("://") {
            url.to_owned()
        } else if let Some(source) = self.source {
            let joined = source.join(if url.is_empty() { "/" } else { url });
            joined.map_or_else(|_| url.to_owned(), String::from)
        } else {
            self.notes
                .add(text("Belgede sunucu adresi yok; baseUrl değişkenine servisin adresini yazın", "The document has no server address; set the baseUrl variable to the address of the service"));
            format!("http://localhost/{}", url.trim_start_matches('/'))
        };
        absolute.trim_end_matches('/').to_owned()
    }

    fn request(
        &mut self,
        path: &str,
        method: &str,
        item: &'a Value,
        operation: &'a Value,
    ) -> ImportedRequest {
        let place = format!("{} {path}", method.to_uppercase());
        let mut parameters: Vec<&'a Value> = Vec::new();
        for parameter in array(item, "parameters")
            .iter()
            .chain(array(operation, "parameters"))
        {
            let parameter = self.follow(parameter);
            // İşlemdeki tanım, yoldaki aynı adlı tanımın yerine geçer.
            parameters.retain(|other| {
                other["name"] != parameter["name"] || other["in"] != parameter["in"]
            });
            parameters.push(parameter);
        }

        let server = [operation, item]
            .iter()
            .find_map(|owner| array(owner, "servers").first());
        let base = match server {
            Some(server) => self.absolute(&server_url(server)),
            None => "{{baseUrl}}".to_owned(),
        };
        let path_text = self.fill_path(path, &parameters);
        let mut spec = RequestSpec::new(&method.to_uppercase(), format!("{base}{path_text}"));

        let mut cookies = Vec::new();
        for parameter in &parameters {
            let name = parameter["name"].as_str().unwrap_or_default();
            let enabled = parameter["required"] == true;
            match parameter["in"].as_str() {
                Some("query") => {
                    for value in self.query_values(parameter, &place) {
                        spec.params.push(row(enabled, name, value));
                    }
                }
                // Belirtime göre bu üçü parametre olarak yok sayılır.
                Some("header")
                    if ["accept", "content-type", "authorization"]
                        .contains(&name.to_ascii_lowercase().as_str()) => {}
                Some("header") => {
                    let value = self.explicit_parameter(parameter);
                    let value = value.as_ref().map(plain).unwrap_or_default();
                    spec.headers.push(row(enabled, name, value));
                }
                Some("cookie") if enabled => {
                    let value = self.explicit_parameter(parameter);
                    let value = value.as_ref().map(plain).unwrap_or_default();
                    cookies.push(format!("{name}={value}"));
                }
                _ => {}
            }
        }
        if self.v2 {
            self.swagger_body(&mut spec, &parameters, operation, &place);
        } else {
            self.openapi_body(&mut spec, operation, &place);
        }
        self.security(&mut spec, &mut cookies, operation, &place);
        if !cookies.is_empty() {
            spec.headers.push(row(true, "Cookie", cookies.join("; ")));
        }
        if operation["callbacks"].is_object() {
            self.notes.add(tr!(
                "{place}: callback tanımları aktarılmadı",
                "{place}: callback definitions were not imported"
            ));
        }
        let name = [&operation["summary"], &operation["operationId"]]
            .iter()
            .find_map(|value| value.as_str().filter(|text| !text.trim().is_empty()));
        let docs = self.docs(item, operation, &parameters);
        ImportedRequest {
            name: name_or(name, path),
            spec,
            docs: Some(docs).filter(|docs| !docs.is_empty()),
        }
    }

    fn docs(
        &mut self,
        item: &'a Value,
        operation: &'a Value,
        parameters: &[&'a Value],
    ) -> RequestDocs {
        let mut docs = RequestDocs {
            description: [operation, item]
                .map(description)
                .into_iter()
                .find(|text| !text.is_empty())
                .unwrap_or_default(),
            ..RequestDocs::default()
        };
        for parameter in parameters {
            // Swagger 2.0'da tür doğrudan parametrededir.
            let schema = match &parameter["content"] {
                _ if self.v2 => *parameter,
                Value::Object(content) => content
                    .values()
                    .next()
                    .map_or(&Value::Null, |media| &media["schema"]),
                _ => &parameter["schema"],
            };
            let place = match parameter["in"].as_str() {
                Some("path") => ParameterPlace::Path,
                Some("query") => ParameterPlace::Query,
                Some("header") => ParameterPlace::Header,
                Some("cookie") => ParameterPlace::Cookie,
                Some("body") => {
                    docs.body_description = description(parameter);
                    docs.body = self.fields(&parameter["schema"]);
                    continue;
                }
                Some("formData") => {
                    let field = self.field(plain(&parameter["name"]), schema, parameter);
                    docs.body.push(field);
                    continue;
                }
                _ => continue,
            };
            let field = self.field(plain(&parameter["name"]), schema, parameter);
            docs.parameters.push(ParameterDocs { place, field });
        }
        let body = self.follow(&operation["requestBody"]);
        if let Some((_, media)) = media_types(body) {
            docs.body_description = description(body);
            docs.body = self.fields(&media["schema"]);
        }
        self.hidden = "writeOnly";
        for (status, response) in operation["responses"].as_object().into_iter().flatten() {
            // `x-` ile başlayanlar belgeye özel eklerdir.
            if !status.starts_with("x-") {
                let response = self.response(status, response, operation);
                docs.responses.push(response);
            }
        }
        self.hidden = "readOnly";
        docs
    }

    fn response(
        &mut self,
        status: &str,
        response: &'a Value,
        operation: &'a Value,
    ) -> ResponseDocs {
        let response = self.follow(response);
        let mut docs = ResponseDocs {
            status: status.to_owned(),
            description: description(response),
            media_type: String::new(),
            example: String::new(),
            generated: false,
            fields: Vec::new(),
        };
        let (kind, schema, written) = if self.v2 {
            let examples = response["examples"].as_object();
            let example = preferred(examples.into_iter().flatten().map(|(k, v)| (&**k, v)));
            let produces = [operation, self.root]
                .into_iter()
                .map(|owner| array(owner, "produces"))
                .find(|list| !list.is_empty())
                .unwrap_or_default();
            let kinds = produces.iter().filter_map(Value::as_str);
            let produced = preferred(kinds.map(|kind| (kind, &Value::Null)));
            let schema = &response["schema"];
            if example.is_none() && schema.is_null() {
                return docs;
            }
            let kind = example.or(produced).map_or("application/json", |(k, _)| k);
            (kind, schema, example.map(|(_, value)| value.clone()))
        } else {
            let Some((kind, media)) = media_types(response) else {
                return docs;
            };
            (kind, &media["schema"], self.example(media))
        };
        kind.clone_into(&mut docs.media_type);
        docs.fields = self.fields(schema);
        let written = written.or_else(|| self.explicit(schema));
        docs.generated = written.is_none();
        let example =
            written.or_else(|| self.sample(schema, &mut Vec::new(), &mut { SAMPLE_BUDGET }));
        docs.example = match example {
            None => String::new(),
            // Bazı belgelerde JSON örneği metin olarak yazılıdır.
            Some(Value::String(text))
                if !matches!(media_kind(kind), Media::Json)
                    || serde_json::from_str::<Value>(&text).is_ok_and(|v| !v.is_string()) =>
            {
                text
            }
            Some(value) if matches!(media_kind(kind), Media::Json) => {
                serde_json::to_string_pretty(&value).unwrap_or_default()
            }
            // Şemadan XML gibi bir metin üretilemez.
            Some(_) => String::new(),
        };
        if docs.example.len() > MAX_EXAMPLE {
            docs.example
                .truncate(docs.example.floor_char_boundary(MAX_EXAMPLE));
            docs.example.push_str("\n…");
        }
        docs.generated &= !docs.example.is_empty();
        docs
    }

    /// Şemadaki alanlar, iç içe olanlar noktalı yoluyla.
    fn fields(&mut self, schema: &'a Value) -> Vec<FieldDocs> {
        let mut fields = Vec::new();
        self.collect_fields(
            schema,
            "",
            &mut Vec::new(),
            &mut { SAMPLE_BUDGET },
            &mut fields,
        );
        fields
    }

    fn collect_fields(
        &mut self,
        schema: &'a Value,
        prefix: &str,
        stack: &mut Vec<&'a str>,
        budget: &mut u32,
        fields: &mut Vec<FieldDocs>,
    ) {
        if *budget == 0 || fields.len() == MAX_FIELDS {
            return;
        }
        *budget -= 1;
        if let Some(reference) = schema["$ref"].as_str() {
            if stack.len() < MAX_REFERENCES && !stack.contains(&reference) {
                stack.push(reference);
                let target = self.follow_once(reference);
                self.collect_fields(target, prefix, stack, budget, fields);
                stack.pop();
            }
            return;
        }
        for part in array(schema, "allOf") {
            self.collect_fields(part, prefix, stack, budget, fields);
        }
        // Gösterilen örnek de ilk seçeneğe göre üretilir.
        for key in ["oneOf", "anyOf"] {
            let mut choices = array(schema, key).iter();
            if let Some(choice) = choices.find(|choice| choice["type"] != "null") {
                self.collect_fields(choice, prefix, stack, budget, fields);
            }
        }
        if schema["items"].is_object() {
            let prefix = format!("{prefix}[]");
            self.collect_fields(&schema["items"], &prefix, stack, budget, fields);
        }
        for (name, property) in schema["properties"].as_object().into_iter().flatten() {
            if self.follow(property)[self.hidden] == true {
                continue;
            }
            if fields.len() == MAX_FIELDS {
                return;
            }
            let path = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}.{name}")
            };
            let mut field = self.field(path.clone(), property, property);
            field.required = is_required(schema, name);
            fields.push(field);
            self.collect_fields(property, &path, stack, budget, fields);
        }
    }

    /// `owner` açıklamanın ve zorunluluğun yazıldığı yerdir.
    fn field(&mut self, name: String, schema: &'a Value, owner: &'a Value) -> FieldDocs {
        let target = self.unwrap(schema);
        let (kind, format) = self.kind(target, 0);
        let mut text = description(owner);
        if text.is_empty() {
            text = description(target);
        }
        let mut values = array(target, "enum");
        if values.is_empty() {
            values = array(self.unwrap(&target["items"]), "enum");
        }
        FieldDocs {
            name,
            kind,
            format,
            allowed: values.iter().filter(|v| !v.is_null()).map(plain).collect(),
            required: owner["required"] == true,
            description: text,
        }
    }

    /// `$ref`'i ve tek şemayı saran `allOf`'u açar.
    fn unwrap(&mut self, schema: &'a Value) -> &'a Value {
        let mut schema = self.follow(schema);
        for _ in 0..MAX_REFERENCES {
            let mut inner = ["allOf", "oneOf", "anyOf"].into_iter().flat_map(|key| {
                array(schema, key)
                    .iter()
                    .filter(|part| part["type"] != "null")
            });
            match (inner.next(), inner.next()) {
                (Some(only), None) if schema["properties"].is_null() => {
                    schema = self.follow(only);
                }
                _ => break,
            }
        }
        schema
    }

    /// Tür ve ek biçim. Birden çok türe izin veriliyorsa tür `a | b` olur.
    fn kind(&mut self, schema: &'a Value, depth: u32) -> (String, String) {
        let format = plain(&schema["format"]);
        let kind = match &schema["type"] {
            Value::Array(kinds) => {
                let kinds = kinds.iter().filter(|kind| *kind != "null").map(plain);
                kinds.collect::<Vec<_>>().join(" | ")
            }
            Value::Null
                if schema["properties"].is_object() || !array(schema, "allOf").is_empty() =>
            {
                "object".into()
            }
            kind => plain(kind),
        };
        if kind == "array" && depth < 4 {
            let items = self.unwrap(&schema["items"]);
            let (kind, format) = self.kind(items, depth + 1);
            return (format!("{kind}[]"), format);
        }
        (kind, format)
    }

    /// `{id}` yerine örnek değeri, yoksa `{{id}}` başvurusunu koyar.
    ///
    /// Uydurma bir değer konmaz; yanlışlıkla gerçek bir kayıt silinebilir.
    fn fill_path(&mut self, path: &str, parameters: &[&'a Value]) -> String {
        let mut output = String::new();
        let mut rest = path;
        while let Some((before, after)) = rest.split_once('{') {
            let Some((name, tail)) = after.split_once('}') else {
                break;
            };
            output.push_str(before);
            let parameter = parameters
                .iter()
                .find(|item| item["in"] == "path" && item["name"] == name);
            let value = parameter.and_then(|parameter| self.explicit_parameter(parameter));
            match value.as_ref().map(plain).filter(|text| !text.is_empty()) {
                Some(text) => output.push_str(&encode_segment(&text)),
                None => output.push_str(&format!("{{{{{}}}}}", variable_name(name))),
            }
            rest = tail;
        }
        output + rest
    }

    fn query_values(&mut self, parameter: &'a Value, place: &str) -> Vec<String> {
        let style = parameter["style"].as_str().unwrap_or("form");
        if !self.v2 && style != "form" {
            let name = plain(&parameter["name"]);
            self.notes.add(tr!(
                "{place}: \"{name}\" parametresinin {style} yazımı desteklenmiyor",
                "{place}: the {style} style of parameter \"{name}\" is not supported"
            ));
        }
        let repeated = if self.v2 {
            parameter["collectionFormat"] == "multi"
        } else {
            parameter["explode"] != false
        };
        match self.explicit_parameter(parameter) {
            Some(Value::Array(items)) if repeated && !items.is_empty() => {
                items.iter().map(plain).collect()
            }
            Some(Value::Array(items)) => {
                vec![items.iter().map(plain).collect::<Vec<_>>().join(",")]
            }
            Some(value) => vec![plain(&value)],
            None => vec![String::new()],
        }
    }

    /// Belgede yazılı örnek veya varsayılan değer; üretilmiş değer değil.
    fn explicit_parameter(&mut self, parameter: &'a Value) -> Option<Value> {
        if let Some(value) = self.example(parameter) {
            return Some(value);
        }
        if self.v2 {
            return parameter.get("x-example").cloned().or_else(|| {
                self.explicit(&parameter["items"])
                    .map(|v| Value::Array(vec![v]))
            });
        }
        if let Some((_, media)) = parameter["content"]
            .as_object()
            .and_then(|c| c.iter().next())
        {
            return self.example(media);
        }
        let schema = self.follow(&parameter["schema"]);
        self.explicit(schema).or_else(|| {
            let item = self.explicit(&schema["items"])?;
            Some(Value::Array(vec![item]))
        })
    }

    fn explicit(&mut self, schema: &'a Value) -> Option<Value> {
        let schema = self.follow(schema);
        self.example(schema)
    }

    /// `example`, `examples`, `default`, `const` ve `enum` alanlarına bakar.
    fn example(&mut self, value: &'a Value) -> Option<Value> {
        if let Some(example) = value.get("example") {
            return Some(example.clone());
        }
        match value.get("examples") {
            // Media type ve parametrelerde adlandırılmış örnekler.
            Some(Value::Object(examples)) => {
                if let Some((_, first)) = examples.iter().next()
                    && let Some(example) = self.follow(first).get("value")
                {
                    return Some(example.clone());
                }
            }
            Some(Value::Array(examples)) if !examples.is_empty() => {
                return Some(examples[0].clone());
            }
            _ => {}
        }
        value
            .get("default")
            .or_else(|| value.get("const"))
            .or_else(|| array(value, "enum").first())
            .cloned()
    }

    fn openapi_body(&mut self, spec: &mut RequestSpec, operation: &'a Value, place: &str) {
        let body = self.follow(&operation["requestBody"]);
        let Some((kind, media)) = media_types(body) else {
            return;
        };
        let schema = self.follow(&media["schema"]);
        let sample = self
            .example(media)
            .or_else(|| self.sample(&media["schema"], &mut Vec::new(), &mut { SAMPLE_BUDGET }));
        match media_kind(kind) {
            Media::Form => {
                let fields = object(sample).into_iter();
                spec.body = Body::Form {
                    fields: fields
                        .map(|(key, value)| {
                            let enabled = is_required(schema, &key);
                            row(enabled, &key, plain(&value))
                        })
                        .collect(),
                };
            }
            Media::Multipart => {
                let mut parts = Vec::new();
                for (key, value) in object(sample) {
                    let property = self.follow(&schema["properties"][&key]);
                    let items = self.follow(&property["items"]);
                    let file = [property, items].iter().any(|schema| {
                        schema["format"] == "binary" || schema.get("contentMediaType").is_some()
                    });
                    parts.push(part(is_required(schema, &key), key, file, plain(&value)));
                }
                spec.body = Body::Multipart { parts };
            }
            other => self.raw_body(spec, other, kind, sample, place),
        }
    }

    fn swagger_body(
        &mut self,
        spec: &mut RequestSpec,
        parameters: &[&'a Value],
        operation: &'a Value,
        place: &str,
    ) {
        let consumes = [operation, self.root]
            .into_iter()
            .map(|owner| array(owner, "consumes"))
            .find(|list| !list.is_empty())
            .unwrap_or_default();
        let kinds = consumes.iter().filter_map(Value::as_str);
        let kind = preferred(kinds.map(|kind| (kind, &Value::Null))).map(|(kind, _)| kind);

        if let Some(body) = parameters.iter().find(|item| item["in"] == "body") {
            let schema = &body["schema"];
            let sample = self.sample(schema, &mut Vec::new(), &mut { SAMPLE_BUDGET });
            let kind = kind.unwrap_or("application/json");
            return self.raw_body(spec, media_kind(kind), kind, sample, place);
        }
        let form: Vec<_> = parameters
            .iter()
            .filter(|item| item["in"] == "formData")
            .collect();
        if form.is_empty() {
            return;
        }
        let has_file = form.iter().any(|item| item["type"] == "file");
        let multipart = has_file || consumes.iter().any(|kind| kind == "multipart/form-data");
        let mut parts = Vec::new();
        for item in form {
            let value = self.explicit_parameter(item);
            let value = value.as_ref().map(plain).unwrap_or_default();
            let (enabled, file) = (item["required"] == true, item["type"] == "file");
            parts.push(part(enabled, plain(&item["name"]), file, value));
        }
        spec.body = if multipart {
            Body::Multipart { parts }
        } else {
            let fields = parts.into_iter().map(|part| Field {
                enabled: part.enabled,
                key: part.key,
                value: match part.value {
                    PartValue::Text { text } => text,
                    PartValue::File { path } => path,
                },
            });
            Body::Form {
                fields: fields.collect(),
            }
        };
    }

    fn raw_body(
        &mut self,
        spec: &mut RequestSpec,
        media: Media,
        kind: &str,
        sample: Option<Value>,
        place: &str,
    ) {
        match media {
            Media::Json => {
                let sample = sample.unwrap_or(Value::Null);
                spec.body = Body::Json {
                    // Değerlerin JSON'a çevrilmesi başarısız olmaz.
                    text: serde_json::to_string_pretty(&sample).unwrap_or_default(),
                };
                if kind != "application/json" && !kind.contains('*') {
                    spec.headers.push(row(true, "Content-Type", kind.into()));
                }
            }
            _ => {
                let text = match sample {
                    Some(Value::String(text)) => text,
                    _ => {
                        self.notes.add(tr!(
                            "{place}: {kind} gövdesi için örnek üretilemedi",
                            "{place}: no example could be generated for the {kind} body"
                        ));
                        String::new()
                    }
                };
                spec.body = Body::Text { text };
                spec.headers.push(row(true, "Content-Type", kind.into()));
            }
        }
    }

    /// Şemaya uyan örnek değer; kendine başvuran şemada `None`.
    fn sample(
        &mut self,
        schema: &'a Value,
        stack: &mut Vec<&'a str>,
        budget: &mut u32,
    ) -> Option<Value> {
        *budget = budget.checked_sub(1)?;
        if let Some(reference) = schema["$ref"].as_str() {
            if stack.len() == MAX_REFERENCES || stack.contains(&reference) {
                return None;
            }
            stack.push(reference);
            let target = self.follow_once(reference);
            let value = self.sample(target, stack, budget);
            stack.pop();
            return value;
        }
        if let Some(value) = self.example(schema) {
            return Some(value);
        }
        for key in ["oneOf", "anyOf"] {
            let choice = array(schema, key)
                .iter()
                .find(|choice| choice["type"] != "null");
            if let Some(choice) = choice {
                return self.sample(choice, stack, budget);
            }
        }
        let kind = match &schema["type"] {
            Value::Array(kinds) => kinds.iter().find(|kind| *kind != "null"),
            kind => Some(kind),
        }
        .and_then(Value::as_str);
        let parts = array(schema, "allOf");
        if !parts.is_empty() || schema["properties"].is_object() || kind == Some("object") {
            let mut merged = Map::new();
            for part in parts {
                match self.sample(part, stack, budget) {
                    Some(Value::Object(fields)) => merged.extend(fields),
                    // Tek bir enum'u veya metni saran allOf.
                    Some(value) if parts.len() == 1 => return Some(value),
                    _ => {}
                }
            }
            for (name, property) in schema["properties"].as_object().into_iter().flatten() {
                let hidden = self.follow(property)[self.hidden] == true;
                if !hidden && let Some(value) = self.sample(property, stack, budget) {
                    merged.insert(name.clone(), value);
                }
            }
            return Some(Value::Object(merged));
        }
        Some(match kind {
            Some("array") => {
                let item = self.sample(&schema["items"], stack, budget);
                Value::Array(item.into_iter().collect())
            }
            Some("integer" | "number") => schema.get("minimum").cloned().unwrap_or(0.into()),
            Some("boolean") => false.into(),
            Some("string") => match schema["format"].as_str() {
                Some("date-time") => "2026-01-01T00:00:00Z",
                Some("date") => "2026-01-01",
                Some("uuid") => "00000000-0000-0000-0000-000000000000",
                Some("email") => "ad@example.com",
                Some("uri") => "https://example.com",
                Some("password" | "binary" | "byte") => "",
                _ => "string",
            }
            .into(),
            _ => Value::Null,
        })
    }

    fn security(
        &mut self,
        spec: &mut RequestSpec,
        cookies: &mut Vec<String>,
        operation: &'a Value,
        place: &str,
    ) {
        let requirements = operation
            .get("security")
            .unwrap_or(&self.root["security"])
            .as_array();
        let Some(requirement) = requirements
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
            .find(|requirement| !requirement.is_empty())
        else {
            return;
        };
        let schemes = if self.v2 {
            &self.root["securityDefinitions"]
        } else {
            &self.root["components"]["securitySchemes"]
        };
        for name in requirement.keys() {
            let scheme = self.follow(&schemes[name]);
            let kind = scheme["type"].as_str().unwrap_or_default();
            let http = scheme["scheme"].as_str().unwrap_or_default();
            let auth = match (kind, http.to_ascii_lowercase().as_str()) {
                ("basic", _) | ("http", "basic") => {
                    self.variable("username", false);
                    self.variable("password", true);
                    Auth::Basic {
                        username: "{{username}}".into(),
                        password: "{{password}}".into(),
                    }
                }
                ("http", "bearer") => self.bearer(),
                ("http", "negotiate") => Auth::Kerberos {
                    spn: None,
                    delegate: false,
                },
                ("oauth2" | "openIdConnect", _) => {
                    self.notes.add(tr!(
                        "\"{name}\": OAuth 2.0 ile token alma desteklenmiyor; token değişkenine elle girin", "\"{name}\": obtaining a token with OAuth 2.0 is not supported; enter it in the token variable manually"
                    ));
                    self.bearer()
                }
                ("apiKey", _) => {
                    self.variable("apiKey", true);
                    let key = plain(&scheme["name"]);
                    let placement = match scheme["in"].as_str() {
                        Some("cookie") => {
                            cookies.push(format!("{key}={{{{apiKey}}}}"));
                            continue;
                        }
                        Some("query") => ApiKeyPlacement::Query,
                        _ => ApiKeyPlacement::Header,
                    };
                    Auth::ApiKey {
                        name: key,
                        value: "{{apiKey}}".into(),
                        placement,
                    }
                }
                _ => {
                    self.notes.add(tr!(
                        "\"{name}\" kimlik doğrulaması desteklenmiyor ({kind} {http})",
                        "Authentication \"{name}\" is not supported ({kind} {http})"
                    ));
                    continue;
                }
            };
            if matches!(spec.auth, Auth::None) {
                spec.auth = auth;
            } else {
                self.notes.add(tr!(
                    "{place}: birden çok kimlik doğrulama gerekiyor; \"{name}\" eklenmedi",
                    "{place}: more than one authentication is required; \"{name}\" was not added"
                ));
            }
        }
    }

    fn bearer(&mut self) -> Auth {
        self.variable("token", true);
        Auth::Bearer {
            token: "{{token}}".into(),
        }
    }

    /// Değeri kullanıcının gireceği değişken.
    fn variable(&mut self, key: &str, secret: bool) {
        if !self.variables.iter().any(|variable| variable.key == key) {
            self.variables.push(ImportedVariable {
                key: key.into(),
                value: String::new(),
                secret,
            });
        }
    }

    /// `$ref` zincirini izler; başvuru yoksa değerin kendisini döndürür.
    fn follow(&mut self, mut value: &'a Value) -> &'a Value {
        for _ in 0..16 {
            match value["$ref"].as_str() {
                Some(reference) => value = self.follow_once(reference),
                None => return value,
            }
        }
        &Value::Null
    }

    fn follow_once(&mut self, reference: &'a str) -> &'a Value {
        let found = reference.strip_prefix('#').and_then(|pointer| {
            let pointer = pointer.replace('+', "%2B").replace('&', "%26");
            let encoded = format!("={pointer}");
            let (_, pointer) = url::form_urlencoded::parse(encoded.as_bytes()).next()?;
            self.root.pointer(&pointer)
        });
        found.unwrap_or_else(|| {
            // Başka dosya veya adres kendiliğinden okunmaz.
            self.notes.add(tr!(
                "Çözülemeyen $ref: {reference}",
                "Unresolved $ref: {reference}"
            ));
            &Value::Null
        })
    }
}

#[derive(Clone, Copy)]
enum Media {
    Json,
    Form,
    Multipart,
    Other,
}

fn media_kind(kind: &str) -> Media {
    let kind = kind.split(';').next().unwrap_or_default().trim();
    match kind.to_ascii_lowercase().as_str() {
        "application/json" | "text/json" | "*/*" | "application/*" => Media::Json,
        kind if kind.ends_with("+json") => Media::Json,
        "application/x-www-form-urlencoded" => Media::Form,
        "multipart/form-data" => Media::Multipart,
        _ => Media::Other,
    }
}

/// JSON varsa onu, yoksa form türlerini, o da yoksa ilk türü seçer.
fn preferred<'k, 'v>(
    kinds: impl Iterator<Item = (&'k str, &'v Value)>,
) -> Option<(&'k str, &'v Value)> {
    kinds.min_by_key(|(kind, _)| match media_kind(kind) {
        Media::Json if *kind == "application/json" => 0,
        Media::Json => 1,
        Media::Form | Media::Multipart => 2,
        Media::Other => 3,
    })
}

fn tag_folder<'f>(root: &'f mut ImportedFolder, tag: &str) -> &'f mut ImportedFolder {
    let name = name_or(Some(tag), "Etiketsiz");
    let index = root
        .folders
        .iter()
        .position(|folder| folder.name == name)
        .unwrap_or_else(|| {
            root.folders.push(ImportedFolder {
                name,
                ..ImportedFolder::default()
            });
            root.folders.len() - 1
        });
    &mut root.folders[index]
}

/// Adresteki `{degisken}` yerlerini varsayılanlarıyla doldurur.
fn server_url(server: &Value) -> String {
    let mut url = plain(&server["url"]);
    for (name, variable) in server["variables"].as_object().into_iter().flatten() {
        url = url.replace(&format!("{{{name}}}"), &plain(&variable["default"]));
    }
    url
}

fn encode_segment(text: &str) -> String {
    let Ok(mut url) = Url::parse("http://h") else {
        return text.to_owned();
    };
    if let Ok(mut segments) = url.path_segments_mut() {
        segments.push(text);
    }
    url.path().trim_start_matches('/').to_owned()
}

fn description(value: &Value) -> String {
    let text = value["description"].as_str().unwrap_or_default();
    text.trim().to_owned()
}

fn media_types(owner: &Value) -> Option<(&str, &Value)> {
    let content = owner["content"].as_object()?;
    preferred(content.iter().map(|(kind, media)| (&**kind, media)))
}

fn is_required(schema: &Value, name: &str) -> bool {
    array(schema, "required").iter().any(|item| item == name)
}

fn object(value: Option<Value>) -> Map<String, Value> {
    match value {
        Some(Value::Object(fields)) => fields,
        _ => Map::new(),
    }
}

fn row(enabled: bool, key: &str, value: String) -> Field {
    Field {
        enabled,
        key: key.into(),
        value,
    }
}

fn part(enabled: bool, key: String, file: bool, value: String) -> MultipartPart {
    MultipartPart {
        enabled,
        key,
        value: if file {
            PartValue::File {
                path: String::new(),
            }
        } else {
            PartValue::Text { text: value }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::parse;

    fn import(text: &str, source: &str) -> Imported {
        parse(text, Url::parse(source).ok().as_ref()).unwrap()
    }

    fn find<'i>(folder: &'i ImportedFolder, name: &str) -> &'i RequestSpec {
        fn search<'i>(folder: &'i ImportedFolder, name: &str) -> Option<&'i RequestSpec> {
            let own = folder.requests.iter().find(|request| request.name == name);
            own.map(|request| &request.spec)
                .or_else(|| folder.folders.iter().find_map(|inner| search(inner, name)))
        }
        search(folder, name).unwrap_or_else(|| panic!("{name} yok"))
    }

    fn rows(fields: &[Field]) -> Vec<(bool, &str, &str)> {
        fields
            .iter()
            .map(|field| (field.enabled, &*field.key, &*field.value))
            .collect()
    }

    fn json_body(spec: &RequestSpec) -> Value {
        match &spec.body {
            Body::Json { text } => serde_json::from_str(text).unwrap(),
            _ => panic!("JSON gövde bekleniyordu"),
        }
    }

    /// ASP.NET Core'un (Swashbuckle) ürettiği belgenin biçiminde.
    const OPENAPI: &str = r##"{
      "openapi": "3.0.1",
      "info": {"title": "Sipariş  API", "version": "v1"},
      "servers": [{"url": "/api/{surum}", "variables": {"surum": {"default": "v2"}}}, {"url": "https://diger"}],
      "tags": [{"name": "Siparişler"}, {"name": "Boş"}],
      "security": [{"Bearer": []}],
      "paths": {
        "/orders/{id}": {
          "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}],
          "get": {"tags": ["Siparişler"], "summary": "Sipariş getir",
            "parameters": [
              {"name": "alan", "in": "query", "schema": {"type": "array", "items": {"type": "string"}}, "example": ["a", "b"]},
              {"name": "dil", "in": "query", "required": true, "schema": {"$ref": "#/components/schemas/Dil"}},
              {"name": "X-Iz", "in": "header", "required": true, "schema": {"type": "string", "default": "1"}},
              {"name": "Accept", "in": "header", "schema": {"type": "string"}}
            ]},
          "delete": {"tags": ["Siparişler"], "operationId": "sil", "security": []}
        },
        "/orders": {"post": {"tags": ["Siparişler"], "summary": "Oluştur",
          "requestBody": {"content": {
            "text/json": {"schema": {"$ref": "#/components/schemas/Siparis"}},
            "application/json": {"schema": {"$ref": "#/components/schemas/Siparis"}}}}}},
        "/dosya/{ad}": {"put": {
          "parameters": [{"name": "ad", "in": "path", "example": "a b/c"}],
          "requestBody": {"content": {"multipart/form-data": {"schema": {"type": "object", "required": ["belge"],
            "properties": {"belge": {"type": "string", "format": "binary"}, "not": {"type": "string"}}}}}}}},
        "/xml": {"post": {"security": [{"sso": []}], "requestBody": {"content": {"application/xml": {"schema": {"type": "object"}}}}}}
      },
      "components": {
        "securitySchemes": {"Bearer": {"type": "http", "scheme": "bearer"}, "sso": {"type": "oauth2"}},
        "schemas": {
          "Dil": {"type": "string", "enum": ["tr", "en"]},
          "Taban": {"type": "object", "properties": {"id": {"type": "integer", "readOnly": true}, "tarih": {"type": "string", "format": "date"}}},
          "Siparis": {"allOf": [{"$ref": "#/components/schemas/Taban"}], "properties": {
            "ad": {"type": ["null", "string"]}, "tutar": {"type": "number", "example": 12.5},
            "dil": {"allOf": [{"$ref": "#/components/schemas/Dil"}]},
            "alt": {"type": "array", "items": {"$ref": "#/components/schemas/Siparis"}},
            "ust": {"$ref": "#/components/schemas/Siparis"},
            "dis": {"$ref": "ortak.json#/X"}}}
        }
      }
    }"##;

    #[test]
    fn openapi_3_becomes_a_collection() {
        let imported = import(OPENAPI, "https://sunucu:8443/swagger/v1/swagger.json");
        assert_eq!(imported.root.name, "Sipariş API");
        assert_eq!(imported.request_count(), 5);
        let folders: Vec<_> = imported.root.folders.iter().map(|f| &*f.name).collect();
        assert_eq!(folders, ["Siparişler"]);
        assert_eq!(imported.variables[0].value, "https://sunucu:8443/api/v2");

        let get = find(&imported.root, "Sipariş getir");
        assert_eq!(
            (&*get.method, &*get.url),
            ("GET", "{{baseUrl}}/orders/{{id}}")
        );
        assert_eq!(
            rows(&get.params),
            [
                (false, "alan", "a"),
                (false, "alan", "b"),
                (true, "dil", "tr")
            ]
        );
        assert_eq!(rows(&get.headers), [(true, "X-Iz", "1")]);
        assert!(matches!(&get.auth, Auth::Bearer { token } if token == "{{token}}"));
        assert!(matches!(find(&imported.root, "sil").auth, Auth::None));

        let create = find(&imported.root, "Oluştur");
        assert_eq!(
            json_body(create),
            serde_json::json!({"tarih": "2026-01-01", "ad": "string", "tutar": 12.5,
                "dil": "tr", "alt": [], "dis": null})
        );
        assert!(create.headers.is_empty());

        let file = find(&imported.root, "/dosya/{ad}");
        assert_eq!(file.url, "{{baseUrl}}/dosya/a%20b%2Fc");
        let Body::Multipart { parts } = &file.body else {
            panic!("multipart bekleniyordu");
        };
        assert!(parts[0].enabled && matches!(parts[0].value, PartValue::File { .. }));
        assert!(!parts[1].enabled && matches!(parts[1].value, PartValue::Text { .. }));

        let notes = imported.notes.join("\n");
        for expected in [
            "https://diger",
            "ortak.json",
            "application/xml",
            "OAuth 2.0",
        ] {
            assert!(notes.contains(expected), "{expected}: {notes}");
        }
        let secret: Vec<_> = imported.variables.iter().filter(|v| v.secret).collect();
        assert_eq!((secret.len(), &*secret[0].key), (1, "token"));
    }

    #[test]
    fn swagger_2_becomes_a_collection() {
        let text = r##"{
          "swagger": "2.0", "info": {"title": "Eski"}, "host": "eski:81", "basePath": "/v1/",
          "schemes": ["http", "https"], "consumes": ["application/json"],
          "securityDefinitions": {"k": {"type": "apiKey", "in": "query", "name": "anahtar"}, "b": {"type": "basic"}},
          "paths": {
            "/a": {"post": {"security": [{"k": []}],
              "parameters": [{"in": "body", "name": "x", "schema": {"$ref": "#/definitions/A~1B"}},
                {"in": "query", "name": "ids", "type": "array", "items": {"type": "integer", "default": 3}}]}},
            "/f": {"post": {"security": [{"b": []}], "consumes": ["application/x-www-form-urlencoded"],
              "parameters": [{"in": "formData", "name": "p", "type": "string", "required": true, "default": "1"}]}},
            "/g": {"post": {"parameters": [{"in": "formData", "name": "d", "type": "file"}]}}
          },
          "definitions": {"A/B": {"type": "object", "properties": {"n": {"type": "integer", "minimum": 5}}}}
        }"##;
        let imported = import(text, "");
        assert_eq!(imported.variables[0].value, "https://eski:81/v1");
        let a = find(&imported.root, "/a");
        assert_eq!(json_body(a), serde_json::json!({"n": 5}));
        assert_eq!(rows(&a.params), [(false, "ids", "3")]);
        assert!(
            matches!(&a.auth, Auth::ApiKey { name, placement: ApiKeyPlacement::Query, .. } if name == "anahtar")
        );
        let f = find(&imported.root, "/f");
        assert!(matches!(&f.body, Body::Form { fields } if rows(fields) == [(true, "p", "1")]));
        assert!(matches!(&f.auth, Auth::Basic { password, .. } if password == "{{password}}"));
        assert!(matches!(
            find(&imported.root, "/g").body,
            Body::Multipart { .. }
        ));
        // Belge https ile alındıysa ve servis destekliyorsa aynı şema kullanılır.
        let from_http = import(text, "http://x/swagger.json");
        assert_eq!(from_http.variables[0].value, "http://eski:81/v1");
    }

    fn docs<'a>(folder: &'a ImportedFolder, name: &str) -> &'a RequestDocs {
        let mut requests = folder.folders.iter().flat_map(|f| &f.requests);
        let found = folder.requests.iter().find(|r| r.name == name);
        let found = found.or_else(|| requests.find(|r| r.name == name));
        found.unwrap().docs.as_ref().unwrap()
    }

    fn summary(fields: &[FieldDocs]) -> Vec<(&str, &str, bool)> {
        fields
            .iter()
            .map(|field| (&*field.name, &*field.kind, field.required))
            .collect()
    }

    #[test]
    fn descriptions_types_and_responses_are_kept() {
        let text = r##"{
          "openapi": "3.0.1", "info": {"title": "A", "description": "Genel"},
          "paths": {"/s/{id}": {"put": {"summary": "Güncelle", "description": " Siparişi günceller. ",
            "parameters": [
              {"name": "id", "in": "path", "required": true, "description": "Sipariş no", "schema": {"type": "integer", "format": "int64"}},
              {"name": "dil", "in": "query", "schema": {"$ref": "#/components/schemas/Dil"}},
              {"name": "no", "in": "query", "schema": {"type": "array", "items": {"type": "integer"}}}],
            "requestBody": {"description": "Yeni hali", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/S"}}}},
            "responses": {
              "200": {"description": "Tamam", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/S"}}}},
              "400": {"description": "Hatalı", "content": {"application/json": {"example": {"hata": "tutar"}}}},
              "404": {"$ref": "#/components/responses/Yok"},
              "x-ek": {}}}}},
          "components": {
            "responses": {"Yok": {"description": "Bulunamadı"}},
            "schemas": {
              "Dil": {"type": "string", "description": "Dil kodu", "enum": ["tr", "en"]},
              "S": {"type": "object", "required": ["tutar"], "properties": {
                "alt": {"type": "array", "items": {"$ref": "#/components/schemas/S"}},
                "dil": {"allOf": [{"$ref": "#/components/schemas/Dil"}], "description": "Yazışma dili"},
                "no": {"type": "integer", "readOnly": true},
                "parola": {"type": "string", "writeOnly": true},
                "satir": {"type": "array", "items": {"type": "object", "properties": {"adet": {"type": "integer"}}}},
                "tutar": {"type": ["number", "null"], "description": "KDV dahil"}}}}}
        }"##;
        let imported = import(text, "");
        let docs = docs(&imported.root, "Güncelle");
        assert_eq!(docs.description, "Siparişi günceller.");
        let parameters: Vec<_> = docs.parameters.iter().map(|p| p.field.clone()).collect();
        assert_eq!(
            summary(&parameters),
            [
                ("id", "integer", true),
                ("dil", "string", false),
                ("no", "integer[]", false)
            ]
        );
        assert_eq!(docs.parameters[0].place, ParameterPlace::Path);
        assert_eq!(parameters[0].format, "int64");
        assert_eq!(parameters[1].description, "Dil kodu");
        assert_eq!(parameters[1].allowed, ["tr", "en"]);

        assert_eq!(docs.body_description, "Yeni hali");
        assert_eq!(
            summary(&docs.body),
            [
                ("alt", "object[]", false),
                ("dil", "string", false),
                ("parola", "string", false),
                ("satir", "object[]", false),
                ("satir[].adet", "integer", false),
                ("tutar", "number", true)
            ]
        );
        assert_eq!(docs.body[1].description, "Yazışma dili");
        assert_eq!(docs.body[1].allowed, ["tr", "en"]);

        let [ok, bad, missing] = &docs.responses[..] else {
            panic!("üç yanıt bekleniyordu: {:?}", docs.responses);
        };
        assert_eq!((&*ok.status, ok.generated), ("200", true));
        let example: Value = serde_json::from_str(&ok.example).unwrap();
        assert!(example.get("no").is_some() && example.get("parola").is_none());
        assert!(ok.fields.iter().any(|field| field.name == "no"));
        assert!(!bad.generated && bad.example.contains("tutar"));
        assert_eq!(
            (&*missing.description, &*missing.example),
            ("Bulunamadı", "")
        );
        assert!(imported.notes.iter().any(|note| note.contains("etiket")));
        // İstek örneği yanıttan etkilenmez.
        let body = json_body(find(&imported.root, "Güncelle"));
        assert!(body.get("no").is_none() && body.get("parola").is_some());
    }

    #[test]
    fn swagger_2_docs_are_kept() {
        let text = r##"{
          "swagger": "2.0", "info": {"title": "Eski"}, "host": "h", "produces": ["application/json"],
          "paths": {
            "/a": {"post": {"parameters": [
                {"in": "body", "name": "x", "description": "Kayıt", "schema": {"$ref": "#/definitions/A"}},
                {"in": "query", "name": "n", "type": "integer", "description": "Sayı"}],
              "responses": {
                "200": {"description": "Oldu", "schema": {"$ref": "#/definitions/A"}, "examples": {"application/json": {"n": 7}}},
                "204": {"description": "Boş"}}}},
            "/f": {"post": {"parameters": [{"in": "formData", "name": "p", "type": "number", "required": true}]}},
            "/bos": {"get": {}}
          },
          "definitions": {"A": {"type": "object", "properties": {"n": {"type": "integer"}}}}
        }"##;
        let imported = import(text, "");
        let a = docs(&imported.root, "/a");
        assert_eq!(a.body_description, "Kayıt");
        assert_eq!(summary(&a.body), [("n", "integer", false)]);
        assert_eq!(a.parameters[0].field.description, "Sayı");
        assert_eq!(a.responses[0].media_type, "application/json");
        assert!(!a.responses[0].generated && a.responses[0].example.contains('7'));
        assert!(a.responses[1].media_type.is_empty());
        let form = docs(&imported.root, "/f");
        assert_eq!(summary(&form.body), [("p", "number", true)]);
        let empty = imported.root.requests.iter().find(|r| r.name == "/bos");
        assert!(empty.unwrap().docs.is_none());
    }

    #[test]
    fn missing_server_is_reported() {
        let text = r#"{"openapi": "3.1.0", "paths": {"/": {"get": {}}}}"#;
        let imported = parse(text, None).unwrap();
        assert_eq!(imported.variables[0].value, "http://localhost");
        assert!(imported.notes[0].contains("baseUrl"));
        assert_eq!(imported.root.requests[0].name, "/");
    }

    #[test]
    fn exploding_schemas_stay_bounded() {
        // Her şema bir sonrakine on kez başvurur: sınırsız üretim 10^20 değer olurdu.
        let mut schemas = Map::new();
        for index in 0..20 {
            let next = serde_json::json!({"$ref": format!("#/components/schemas/S{}", index + 1)});
            let properties: Map<_, _> = (0..10).map(|n| (format!("p{n}"), next.clone())).collect();
            schemas.insert(
                format!("S{index}"),
                serde_json::json!({"properties": properties}),
            );
        }
        schemas.insert("S20".into(), serde_json::json!({"type": "string"}));
        let body = serde_json::json!({"content": {"application/json": {"schema": {"$ref": "#/components/schemas/S0"}}}});
        let document = serde_json::json!({"openapi": "3.0.0", "components": {"schemas": schemas},
            "paths": {"/": {"post": {"requestBody": body.clone(), "responses": {"200": body}}}}});
        let imported = parse(&document.to_string(), None).unwrap();
        assert!(json_body(&imported.root.requests[0].spec).is_object());
        let docs = imported.root.requests[0].docs.as_ref().unwrap();
        assert_eq!(docs.body.len(), MAX_FIELDS);
        assert_eq!(docs.responses[0].fields.len(), MAX_FIELDS);
        assert!(docs.responses[0].example.len() <= MAX_EXAMPLE + 4);
    }
}
