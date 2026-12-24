#![allow(clippy::unwrap_used)]

use kronos_config::{ConfigError, load_str};

use acheron_core::Config;

fn example(name: &str) -> String {
    std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples")
            .join(name),
    )
    .unwrap()
}

fn problems(yaml: &str) -> Vec<String> {
    match load_str::<Config>(&format!("auth: {{ dev: {{ enabled: true }} }}\n{yaml}")) {
        Err(ConfigError::Invalid(errs)) => errs,
        other => panic!("expected validation errors, got {other:?}"),
    }
}

#[test]
fn examples_are_valid() {
    load_str::<Config>(&example("acheron.dev.yaml")).unwrap();
    let prod = example("acheron.yaml")
        .replace(
            "auth:\n",
            "auth:\n  session:\n    secret: \"0123456789abcdef0123456789abcdef\"\n",
        )
        .replace("aiostreams:\n", "aiostreams:\n  password: secret\n");
    load_str::<Config>(&prod).unwrap();
}

#[test]
fn aiostreams_needs_credentials() {
    let errs = problems("aiostreams: { url: 'http://aio' }\n");
    assert!(
        errs.iter().any(|e| e.starts_with("aiostreams.uuid")),
        "{errs:?}"
    );
    assert!(
        errs.iter().any(|e| e.starts_with("aiostreams.password")),
        "{errs:?}"
    );
}

#[test]
fn library_folders_are_checked() {
    let errs = problems(
        "library: { folders: [{ name: Movies, path: media }, { name: Movies, path: /b }] }\n",
    );
    assert!(errs.iter().any(|e| e.contains("absolute")), "{errs:?}");
    assert!(errs.iter().any(|e| e.contains("unique")), "{errs:?}");
}

#[test]
fn metadata_addons_are_manifests() {
    let errs = problems("metadata: { addons: ['https://example.org'] }\n");
    assert!(
        errs.iter().any(|e| e.starts_with("metadata.addons")),
        "{errs:?}"
    );
}

#[test]
fn unknown_keys_are_rejected() {
    assert!(matches!(
        load_str::<Config>("libary: {}\n"),
        Err(ConfigError::Parse(_))
    ));
}
