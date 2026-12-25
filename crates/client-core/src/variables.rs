//! `{{degisken}}` çözümleme.
//!
//! Değer dört katmandan, [`Layer`] sırasıyla seçilir. Değerler başka değişkenlere
//! başvurabilir. Eksik değişkenler ve döngüler tek hatada, topluca bildirilir.

use crate::tr;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

use serde::Serialize;
use ts_rs::TS;

use crate::environment::VariablePreview;
use crate::secrets::{MASK, Redactor};
use crate::{AppError, ErrorCode};

/// Değişken katmanları, yüksek öncelikten düşüğe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Layer {
    WorkspaceEnvironment,
    Workspace,
    GlobalEnvironment,
    Global,
}

impl Layer {
    /// Kaydın, seçili workspace ve ortama göre katmanını bulur.
    ///
    /// `workspace_id` boşsa kayıt globaldir, `environment_id` boşsa tüm ortamlar
    /// için geçerlidir. Başka workspace'e veya ortama ait kayıt için `None` döner.
    pub fn of(
        workspace_id: Option<&str>,
        environment_id: Option<&str>,
        active_workspace: &str,
        active_environment: Option<&str>,
    ) -> Option<Self> {
        if workspace_id.is_some_and(|id| id != active_workspace) {
            return None;
        }
        if environment_id.is_some() && environment_id != active_environment {
            return None;
        }
        Some(match (workspace_id, environment_id) {
            (Some(_), Some(_)) => Self::WorkspaceEnvironment,
            (Some(_), None) => Self::Workspace,
            (None, Some(_)) => Self::GlobalEnvironment,
            (None, None) => Self::Global,
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Variable {
    pub layer: Layer,
    pub key: String,
    /// Gizli değer okunamadıysa veya henüz girilmediyse boş.
    pub value: Option<String>,
    pub secret: bool,
    pub enabled: bool,
}

// Değer çözülmüş bir sır olabilir; loglara düşmemesi için gizlenir.
impl fmt::Debug for Variable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Variable")
            .field("layer", &self.layer)
            .field("key", &self.key)
            .field("enabled", &self.enabled)
            .finish_non_exhaustive()
    }
}

/// Çözümleme hatası. Yalnızca değişken adlarını taşır, değerleri taşımaz.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", self.describe())]
pub struct ResolveError {
    /// Tanımsız değişkenler; alfabetik ve tekrarsız.
    pub missing: Vec<String>,
    /// Değeri girilmemiş veya şifresi çözülemeyen gizli değişkenler.
    pub unreadable: Vec<String>,
    /// Döngüler; her biri başladığı değişkenle biter: `[a, b, a]`.
    pub cycles: Vec<Vec<String>>,
}

impl ResolveError {
    fn describe(&self) -> String {
        let mut parts = Vec::new();
        if !self.missing.is_empty() {
            parts.push(tr!(
                "Tanımsız değişkenler: {}",
                "Undefined variables: {}",
                self.missing.join(", ")
            ));
        }
        if !self.unreadable.is_empty() {
            parts.push(tr!(
                "Değeri girilmemiş gizli değişkenler: {}",
                "Secret variables without a value: {}",
                self.unreadable.join(", ")
            ));
        }
        for cycle in &self.cycles {
            parts.push(tr!(
                "Değişken döngüsü: {}",
                "Variable cycle: {}",
                cycle.join(" -> ")
            ));
        }
        parts.join("; ")
    }
}

impl From<ResolveError> for AppError {
    fn from(error: ResolveError) -> Self {
        AppError::new(ErrorCode::Variables, error.to_string())
    }
}

/// Her anahtar için geçerli olan değişkeni tutar.
#[derive(Debug, Clone, Default)]
pub struct VariableSet {
    winners: HashMap<String, Variable>,
}

impl VariableSet {
    pub fn new(variables: impl IntoIterator<Item = Variable>) -> Self {
        let mut winners: HashMap<String, Variable> = HashMap::new();
        for variable in variables.into_iter().filter(|v| v.enabled) {
            match winners.get(&variable.key) {
                Some(current) if current.layer <= variable.layer => {}
                _ => {
                    winners.insert(variable.key.clone(), variable);
                }
            }
        }
        Self { winners }
    }

    /// Anahtar için geçerli olan ham (çözülmemiş) değişken.
    pub fn get(&self, key: &str) -> Option<&Variable> {
        self.winners.get(key)
    }

    /// Gizli değişkenlerin çözülmüş değerlerini maskeleyen süzgeç.
    pub fn redactor(&self) -> Redactor {
        let secrets = self.winners.values().filter(|variable| variable.secret);
        // Çözülemeyen değeri kullanan istek zaten gönderilmez.
        Redactor::new(secrets.filter_map(|variable| self.resolve(variable.value.as_deref()?).ok()))
    }

    /// Geçerli değişkenlerin alfabetik listesi; sırlar maskelidir.
    pub fn previews(&self) -> Vec<VariablePreview> {
        let redactor = self.redactor();
        let mut previews: Vec<_> = self
            .winners
            .values()
            .map(|variable| {
                let resolved = self.resolve(&format!("{{{{{}}}}}", variable.key));
                let (value, error) = match resolved {
                    Ok(_) if variable.secret => (MASK.to_owned(), None),
                    Ok(value) => (redactor.redact(&value), None),
                    Err(error) => (String::new(), Some(error.to_string())),
                };
                VariablePreview {
                    key: variable.key.clone(),
                    layer: variable.layer,
                    value,
                    error,
                }
            })
            .collect();
        previews.sort_by(|a, b| a.key.cmp(&b.key));
        previews
    }

    pub fn resolve(&self, template: &str) -> Result<String, ResolveError> {
        self.resolve_all([template]).map(|mut all| all.remove(0))
    }

    /// Birden çok alanı birlikte çözer; hata, bütün alanlardaki sorunları içerir.
    pub fn resolve_all<'t>(
        &self,
        templates: impl IntoIterator<Item = &'t str>,
    ) -> Result<Vec<String>, ResolveError> {
        let mut resolver = Resolver {
            set: self,
            done: HashMap::new(),
            stack: Vec::new(),
            missing: BTreeSet::new(),
            unreadable: BTreeSet::new(),
            cycles: BTreeMap::new(),
        };
        let resolved = templates
            .into_iter()
            .map(|template| resolver.expand(template))
            .collect();
        if resolver.missing.is_empty()
            && resolver.unreadable.is_empty()
            && resolver.cycles.is_empty()
        {
            Ok(resolved)
        } else {
            Err(ResolveError {
                missing: resolver.missing.into_iter().collect(),
                unreadable: resolver.unreadable.into_iter().collect(),
                cycles: resolver.cycles.into_values().collect(),
            })
        }
    }
}

struct Resolver<'a> {
    set: &'a VariableSet,
    done: HashMap<&'a str, String>,
    stack: Vec<&'a str>,
    missing: BTreeSet<String>,
    unreadable: BTreeSet<String>,
    /// Sıralı üyelerine göre tekilleştirilmiş döngüler.
    cycles: BTreeMap<Vec<String>, Vec<String>>,
}

impl<'a> Resolver<'a> {
    fn expand(&mut self, template: &str) -> String {
        let mut output = String::with_capacity(template.len());
        let mut rest = template;
        while let Some(start) = rest.find("{{") {
            output.push_str(&rest[..start]);
            rest = &rest[start..];
            if let Some((name, after)) = parse_reference(rest) {
                let value = self.lookup(name);
                output.push_str(&value);
                rest = after;
            } else {
                // Başvuru değil; tek karakter ilerlemek `{{{ad}}}` yazımını da çözer.
                output.push('{');
                rest = &rest[1..];
            }
        }
        output.push_str(rest);
        output
    }

    /// Hata durumunda boş metin döner; sonuç zaten kullanılmayacaktır.
    fn lookup(&mut self, name: &str) -> String {
        let set = self.set;
        let Some((key, variable)) = set.winners.get_key_value(name) else {
            self.missing.insert(name.to_owned());
            return String::new();
        };
        if let Some(value) = self.done.get(key.as_str()) {
            return value.clone();
        }
        if let Some(position) = self.stack.iter().position(|open| open == key) {
            let mut path: Vec<String> = self.stack[position..]
                .iter()
                .map(|key| (*key).to_owned())
                .collect();
            let mut members = path.clone();
            members.sort();
            path.push(key.clone());
            self.cycles.entry(members).or_insert(path);
            return String::new();
        }
        let Some(raw) = &variable.value else {
            self.unreadable.insert(name.to_owned());
            return String::new();
        };
        self.stack.push(key);
        let value = self.expand(raw);
        self.stack.pop();
        self.done.insert(key, value.clone());
        value
    }
}

/// `{{` ile başlayan metinden değişken adını ve kalan metni ayırır.
pub(crate) fn parse_reference(text: &str) -> Option<(&str, &str)> {
    let body = text.strip_prefix("{{")?;
    let end = body.find("}}")?;
    let name = body[..end].trim();
    if name.is_empty() || name.contains(['{', '}', '\n']) {
        return None;
    }
    Some((name, &body[end + 2..]))
}

#[cfg(test)]
mod tests {
    use super::Layer::*;
    use super::*;

    fn var(layer: Layer, key: &str, value: &str) -> Variable {
        Variable {
            layer,
            key: key.into(),
            value: Some(value.into()),
            secret: false,
            enabled: true,
        }
    }

    fn disabled(layer: Layer, key: &str, value: &str) -> Variable {
        Variable {
            enabled: false,
            ..var(layer, key, value)
        }
    }

    fn globals(pairs: &[(&str, &str)]) -> VariableSet {
        VariableSet::new(pairs.iter().map(|(k, v)| var(Global, k, v)))
    }

    const PRECEDENCE: [Layer; 4] = [WorkspaceEnvironment, Workspace, GlobalEnvironment, Global];

    #[test]
    fn each_layer_overrides_every_lower_layer_in_any_input_order() {
        for first in 0..PRECEDENCE.len() {
            let mut variables: Vec<_> = PRECEDENCE[first..]
                .iter()
                .map(|layer| var(*layer, "host", &format!("{layer:?}")))
                .collect();
            let expected = format!("{:?}", PRECEDENCE[first]);
            for _ in 0..2 {
                let set = VariableSet::new(variables.clone());
                assert_eq!(set.resolve("{{host}}").unwrap(), expected);
                variables.reverse();
            }
        }
    }

    #[test]
    fn workspace_value_beats_environment_specific_global() {
        let set = VariableSet::new([
            var(GlobalEnvironment, "host", "global"),
            var(Workspace, "host", "lokal"),
        ]);
        assert_eq!(set.resolve("{{host}}").unwrap(), "lokal");
    }

    #[test]
    fn disabled_variable_falls_through_to_next_layer() {
        for off in 0..PRECEDENCE.len() - 1 {
            let set = VariableSet::new(PRECEDENCE.iter().enumerate().map(|(i, layer)| {
                let value = format!("{layer:?}");
                if i <= off {
                    disabled(*layer, "host", &value)
                } else {
                    var(*layer, "host", &value)
                }
            }));
            let expected = format!("{:?}", PRECEDENCE[off + 1]);
            assert_eq!(set.resolve("{{host}}").unwrap(), expected);
        }
    }

    #[test]
    fn variable_disabled_everywhere_is_missing() {
        let set = VariableSet::new([disabled(Workspace, "host", "x")]);
        assert_eq!(set.resolve("{{host}}").unwrap_err().missing, ["host"]);
    }

    #[test]
    fn enabled_empty_value_is_not_missing() {
        let set = VariableSet::new([var(Workspace, "x", ""), var(Global, "x", "dolu")]);
        assert_eq!(set.resolve("[{{x}}]").unwrap(), "[]");
    }

    #[test]
    fn all_missing_variables_are_listed_once_across_fields() {
        let set = globals(&[("a", "{{derin}}")]);
        let error = set.resolve_all(["{{z}}/{{a}}", "{{b}} {{z}}"]).unwrap_err();
        assert_eq!(error.missing, ["b", "derin", "z"]);
        assert!(error.cycles.is_empty());
        assert_eq!(error.to_string(), "Tanımsız değişkenler: b, derin, z");
    }

    #[test]
    fn nested_references_use_the_winning_layer() {
        let set = VariableSet::new([
            var(Global, "url", "https://{{host}}:{{port}}"),
            var(Global, "host", "global"),
            var(Workspace, "host", "lokal"),
            var(Global, "port", "8443"),
        ]);
        assert_eq!(set.resolve("{{url}}/v1").unwrap(), "https://lokal:8443/v1");
    }

    #[test]
    fn cycles_are_reported_with_their_path() {
        let set = globals(&[("a", "{{b}}"), ("b", "{{c}}"), ("c", "{{a}}")]);
        let error = set.resolve("{{a}}").unwrap_err();
        assert_eq!(error.cycles, [["a", "b", "c", "a"]]);
        assert!(error.missing.is_empty());
    }

    #[test]
    fn self_reference_is_a_cycle() {
        let error = globals(&[("a", "x{{a}}")]).resolve("{{a}}").unwrap_err();
        assert_eq!(error.cycles, [["a", "a"]]);
    }

    #[test]
    fn same_cycle_entered_from_two_fields_is_reported_once() {
        let set = globals(&[("a", "{{b}}"), ("b", "{{a}}")]);
        let error = set.resolve_all(["{{a}}", "{{b}}"]).unwrap_err();
        assert_eq!(error.cycles.len(), 1);
    }

    #[test]
    fn cycle_and_missing_are_reported_together() {
        let set = globals(&[("a", "{{a}}{{yok}}")]);
        let error = set.resolve("{{a}}").unwrap_err();
        assert_eq!(error.missing, ["yok"]);
        assert_eq!(error.cycles.len(), 1);
    }

    #[test]
    fn shared_dependency_is_not_a_cycle() {
        let set = globals(&[("a", "{{c}}"), ("b", "{{c}}"), ("c", "1")]);
        assert_eq!(set.resolve("{{a}}{{b}}{{c}}").unwrap(), "111");
    }

    #[test]
    fn text_that_is_not_a_reference_is_preserved() {
        let set = globals(&[("ad", "ş"), ("n", "1")]);
        for (template, expected) in [
            ("düz metin", "düz metin"),
            ("{{ ad }}", "ş"),
            ("{{}} {{ad", "{{}} {{ad"),
            (r#"{"a":{"b":{{n}}}}"#, r#"{"a":{"b":1}}"#),
            ("{{{n}}}", "{1}"),
            ("}}{{n}}", "}}1"),
        ] {
            assert_eq!(set.resolve(template).unwrap(), expected, "{template}");
        }
    }

    #[test]
    fn layer_depends_on_active_workspace_and_environment() {
        let of = |ws, env| Layer::of(ws, env, "w1", Some("e1"));
        assert_eq!(of(Some("w1"), Some("e1")), Some(WorkspaceEnvironment));
        assert_eq!(of(Some("w1"), None), Some(Workspace));
        assert_eq!(of(None, Some("e1")), Some(GlobalEnvironment));
        assert_eq!(of(None, None), Some(Global));
        assert_eq!(of(Some("w2"), None), None);
        assert_eq!(of(None, Some("e2")), None);
        assert_eq!(Layer::of(None, Some("e1"), "w1", None), None);
    }

    #[test]
    fn previews_show_the_layer_but_never_a_secret() {
        let secret = Variable {
            secret: true,
            ..var(Workspace, "sifre", "gizli-{{no}}")
        };
        let empty = Variable {
            value: None,
            ..secret.clone()
        };
        let set = VariableSet::new([
            secret,
            var(Global, "no", "7"),
            var(GlobalEnvironment, "baglanti", "u:{{sifre}}@h"),
            var(Global, "bozuk", "{{yok}}"),
            Variable {
                key: "bos".into(),
                ..empty
            },
        ]);
        let previews = set.previews();
        let seen: Vec<_> = previews
            .iter()
            .map(|item| (item.key.as_str(), item.layer, item.value.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                ("baglanti", GlobalEnvironment, "u:••••••@h"),
                ("bos", Workspace, ""),
                ("bozuk", Global, ""),
                ("no", Global, "7"),
                ("sifre", Workspace, MASK),
            ]
        );
        assert!(previews[2].error.as_ref().unwrap().contains("yok"));
        assert_eq!(set.resolve("{{bos}}").unwrap_err().unreadable, ["bos"]);
        assert_eq!(set.redactor().redact("x gizli-7 y"), "x •••••• y");
    }

    #[test]
    fn debug_output_does_not_contain_the_value() {
        let set = globals(&[("token", "cok-gizli")]);
        assert!(!format!("{set:?}").contains("cok-gizli"));
    }
}
