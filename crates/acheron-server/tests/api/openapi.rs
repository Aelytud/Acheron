//! The document must match `docs/api.md` and, through [`Document::check`], every answer the
//! other tests receive.

use std::collections::BTreeSet;

use axum::http::{Method, StatusCode};
use serde_json::{Map, Value};

use crate::support::{As, TestApp};

pub struct Document(Value);

impl Document {
    pub fn new(document: Value) -> Self {
        Self(document)
    }

    /// `METHOD /path` of every operation, without the base path.
    pub fn operations(&self) -> BTreeSet<String> {
        let paths = self.0["paths"].as_object().unwrap();
        paths
            .iter()
            .flat_map(|(path, methods)| {
                let path = path.strip_prefix("/api/v1").unwrap();
                let methods = methods.as_object().unwrap();
                methods
                    .keys()
                    .map(move |m| format!("{} {path}", m.to_uppercase()))
            })
            .collect()
    }

    /// Operation of a request such as `/titles/movie/tt1?x=1`, with its name.
    pub fn operation(&self, method: &Method, path: &str) -> Option<(String, &Value)> {
        let path = path.split('?').next().unwrap();
        let fits = |template: &str| {
            template.split('/').count() == path.split('/').count()
                && template
                    .split('/')
                    .zip(path.split('/'))
                    .all(|(t, p)| t == p || t.starts_with('{'))
        };
        let name = self
            .operations()
            .into_iter()
            .filter_map(|o| o.strip_prefix(&format!("{method} ")).map(str::to_owned))
            .find(|template| fits(template))?;
        let operation = &self.0["paths"][format!("/api/v1{name}")];
        Some((
            format!("{method} {name}"),
            &operation[method.as_str().to_lowercase()],
        ))
    }

    /// Compares a successful exchange with the description of its operation.
    pub fn check(
        &self,
        method: &Method,
        path: &str,
        sent: Option<&Value>,
        answer: (StatusCode, &Value),
    ) {
        let Some((name, operation)) = self.operation(method, path) else {
            return;
        };
        let json = |v: &Value| v["content"]["application/json"]["schema"].clone();
        if let Some(sent) = sent.filter(|v| !v.is_null()) {
            self.validate(
                &json(&operation["requestBody"]),
                sent,
                &format!("{name} body"),
            );
        }
        let (status, body) = answer;
        let response = &operation["responses"][status.as_str()];
        if status == StatusCode::PARTIAL_CONTENT {
            return;
        }
        assert!(response.is_object(), "{name}: {status} is not documented");
        let schema = json(response);
        if schema.is_null() {
            assert!(body.is_null(), "{name}: undocumented answer {body}");
        } else {
            self.validate(&schema, body, &name);
        }
    }

    fn resolve<'a>(&'a self, schema: &'a Value) -> &'a Value {
        match schema["$ref"].as_str() {
            Some(target) => self.0.pointer(target.strip_prefix('#').unwrap()).unwrap(),
            None => schema,
        }
    }

    /// Properties and required fields including those of `allOf`.
    fn fields(&self, schema: &Value) -> (Map<String, Value>, Vec<Value>) {
        let schema = self.resolve(schema);
        let mut properties = schema["properties"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        let mut required = schema["required"].as_array().cloned().unwrap_or_default();
        for part in schema["allOf"].as_array().into_iter().flatten() {
            let (more, needed) = self.fields(part);
            properties.extend(more);
            required.extend(needed);
        }
        (properties, required)
    }

    fn validate(&self, schema: &Value, value: &Value, at: &str) {
        let schema = self.resolve(schema);
        if let Some(options) = schema["anyOf"].as_array() {
            if !value.is_null() {
                self.validate(&options[0], value, at);
            }
            return;
        }
        if let Some(values) = schema["enum"].as_array() {
            assert!(values.contains(value), "{at}: {value} is not in {values:?}");
            return;
        }
        match schema["type"].as_str() {
            Some("array") => {
                let items = value.as_array().unwrap_or_else(|| panic!("{at}: {value}"));
                for item in items {
                    self.validate(&schema["items"], item, &format!("{at}[]"));
                }
            }
            Some("string") => assert!(value.is_string(), "{at}: {value}"),
            Some("boolean") => assert!(value.is_boolean(), "{at}: {value}"),
            Some("integer") => assert!(value.is_u64(), "{at}: {value}"),
            Some("number") => assert!(value.is_number(), "{at}: {value}"),
            _ => {
                let (properties, required) = self.fields(schema);
                let object = value.as_object().unwrap_or_else(|| panic!("{at}: {value}"));
                for name in required {
                    let name = name.as_str().unwrap();
                    assert!(object.contains_key(name), "{at}: {name} is missing");
                }
                for (name, value) in object {
                    let property = properties.get(name);
                    let property = property.unwrap_or_else(|| panic!("{at}: unknown {name}"));
                    self.validate(property, value, &format!("{at}.{name}"));
                }
            }
        }
    }
}

/// `METHOD /path` of the endpoint table, e.g. from ``| GET, POST `/tokens`, DELETE `/tokens/{id}` |``.
fn written_down() -> BTreeSet<String> {
    let text = include_str!("../../../../docs/api.md");
    let mut found = BTreeSet::new();
    for row in text.lines().filter(|l| l.starts_with("| ")) {
        let cell = row.split('|').nth(1).unwrap();
        let parts: Vec<_> = cell.split('`').collect();
        for [methods, path] in parts.as_chunks::<2>().0 {
            let path = path.split('?').next().unwrap();
            for method in methods.split([',', ' ']).filter(|m| !m.is_empty()) {
                found.insert(format!("{method} {path}"));
            }
        }
    }
    found.remove("GET /openapi.json");
    found
}

#[tokio::test]
async fn the_document_is_public_and_has_the_endpoints_of_the_docs() {
    let app = TestApp::new().await;
    let document = app.get(As::Anonymous, "/openapi.json").await.ok();
    assert_eq!(document["openapi"], "3.1.0");
    let written = written_down();
    assert!(written.len() > 25);
    assert_eq!(Document::new(document).operations(), written);
}
