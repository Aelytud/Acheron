#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn acheron(args: &[&str], env: &[(&str, &str)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_acheron"))
        .args(args)
        .env_clear()
        .envs(env.iter().copied())
        .current_dir(repo())
        .output()
        .unwrap()
}

#[test]
fn the_examples_are_valid() {
    let secrets = [
        (
            "ACHERON_AUTH__SESSION__SECRET",
            "0123456789abcdef0123456789abcdef0123456789abcdef",
        ),
        ("ACHERON_AUTH__OIDC__CLIENT_SECRET", "secret"),
        ("ACHERON_AIOSTREAMS__PASSWORD", "secret"),
        (
            "ACHERON_DATABASE__URL",
            "postgres://acheron:secret@localhost/acheron",
        ),
    ];
    let mut count = 0;
    for entry in std::fs::read_dir(repo().join("examples")).unwrap() {
        let path = entry.unwrap().path();
        let config = path.to_str().unwrap();
        let out = acheron(&["validate-config", "--config", config], &secrets);
        let errors = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{config}: {errors}");
        count += 1;
    }
    assert!(count >= 3);
}

#[test]
fn a_missing_secret_is_named() {
    let args = ["validate-config", "--config", "examples/acheron.yaml"];
    let out = acheron(&args, &[]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("ACHERON_AIOSTREAMS__PASSWORD"));
}

#[test]
fn the_schema_in_the_docs_is_current() {
    let out = acheron(&["schema"], &[]);
    let documented = std::fs::read_to_string(repo().join("docs/acheron.schema.json")).unwrap();
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        documented,
        "run: cargo run --bin acheron -- schema --output docs/acheron.schema.json"
    );
}
