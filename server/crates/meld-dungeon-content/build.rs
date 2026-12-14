//! DG-2 codegen: compile authored dungeons into the binary, with the build as the
//! correctness gate.
//!
//! Every `content/**/*.dungeon.toml` is run through the *real* parser + validator
//! ([`meld_dungeon::parse_and_validate`], including the entrance→exit solvability
//! search). If any file is malformed or unsolvable, the build **fails** with a
//! located error — an agent iterating on a dungeon gets a hard compile error, not a
//! broken map that ships. The validated defs are serialized to `$OUT_DIR/dungeons.json`
//! and embedded by `lib.rs`.

use std::path::{Path, PathBuf};

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let content = manifest.join("content");
    println!("cargo:rerun-if-changed=content");
    println!("cargo:rerun-if-changed=build.rs");
    let balance = manifest.join("../../../balance/balance.toml");
    println!("cargo:rerun-if-changed={}", balance.display());
    let walk_speed = walk_speed(&balance);

    let mut files = Vec::new();
    collect(&content, &mut files);
    files.sort();

    let mut defs = Vec::new();
    for path in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        let src = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("dungeon content: cannot read {}: {e}", path.display()));
        let rel = path.strip_prefix(&manifest).unwrap_or(path);
        let checked = meld_dungeon::parse_and_validate(&src).and_then(|def| {
            let errs = meld_dungeon::check_time_limits(&def, walk_speed);
            if errs.is_empty() {
                Ok(def)
            } else {
                Err(errs)
            }
        });
        match checked {
            Ok(def) => defs.push(def),
            Err(errs) => {
                // One hard, located compile error per broken dungeon.
                let mut msg = format!("\n\nauthored dungeon {} is invalid:\n", rel.display());
                for e in &errs {
                    msg.push_str(&format!("  - {e}\n"));
                }
                panic!("{msg}");
            }
        }
    }

    // Deterministic order (files were sorted; keep defs stable by name too).
    defs.sort_by(|a, b| a.name.cmp(&b.name));

    // Reject two dungeons claiming the same name (the runtime keys on it).
    for w in defs.windows(2) {
        if w[0].name == w[1].name {
            panic!("two authored dungeons share the name {:?}", w[0].name);
        }
    }

    let json = serde_json::to_string(&defs).expect("serialize dungeon registry");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("dungeons.json");
    std::fs::write(&out, json).expect("write embedded dungeon registry");
    // Note: build-time validation is silent on success and a hard `panic!` (compile
    // error) on failure — we deliberately don't emit a `cargo:warning` on success,
    // which would show as a spurious warning on every build.
}

/// `[world] avatar_speed_tiles_per_sec` from the balance file.
fn walk_speed(path: &Path) -> f64 {
    let src = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("dungeon content: cannot read {}: {e}", path.display()));
    let table: toml::Table = src.parse().unwrap_or_else(|e| panic!("balance.toml: {e}"));
    table
        .get("world")
        .and_then(|w| w.get("avatar_speed_tiles_per_sec"))
        .and_then(toml::Value::as_float)
        .expect("balance.toml has [world] avatar_speed_tiles_per_sec")
}

/// Recursively collect every `*.dungeon.toml` under `dir` (missing dir = none).
fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with(".dungeon.toml")) {
            out.push(path);
        }
    }
}
