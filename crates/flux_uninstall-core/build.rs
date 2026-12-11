//! Generates the locale registry from `lang/*.xml`.
//!
//! The original application loads one XML file per language; dropping a file in
//! its `lang` folder makes that language appear in the menu. This build script
//! reproduces that behaviour: every `lang/<code>.xml` becomes one entry in the
//! compiled registry, and the display name is read from the file's
//! `<LanguageInfo><displayName>` element.

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

fn extract(content: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = content.find(&open)? + open.len();
    let end = content[start..].find(&close)? + start;
    Some(content[start..end].trim().to_string())
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let lang_dir = manifest.join("lang");
    println!("cargo:rerun-if-changed={}", lang_dir.display());

    let mut files: Vec<PathBuf> = fs::read_dir(&lang_dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("xml"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();

    let mut registry = String::from(
        "/// Every bundled interface language: `(code, native name, source XML)`.",
    );
    registry.push_str("\npub const LANGUAGES: &[(&str, &str, &str)] = &[\n");

    for path in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        let code = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        let content = fs::read_to_string(path).unwrap_or_default();
        let name = extract(&content, "displayName").unwrap_or_else(|| code.clone());
        let abs = path.display().to_string().replace('\\', "/");
        writeln!(registry, "    ({:?}, {:?}, include_str!({:?})),", code, name, abs).unwrap();
    }

    registry.push_str("];\n");

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("languages.rs");
    fs::write(out, registry).expect("write languages.rs");
}
