//! Lists every Rust crate in the workspace's dependency tree, with its licence and home page,
//! for the About page. Read from `cargo metadata`, so it stays right as dependencies change.

use std::io::Write;

fn main() {
    let root = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    println!("cargo:rerun-if-changed={}", root.join("Cargo.lock").display());
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = std::process::Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--offline", "--filter-platform", &std::env::var("TARGET").unwrap_or_else(|_| "x86_64-unknown-linux-gnu".into())])
        .current_dir(&root)
        .output();
    let mut crates: Vec<(String, String, String, String)> = Vec::new();
    if let Some(out) = out.ok().filter(|o| o.status.success()) {
        if let Ok(meta) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
            let members: Vec<&str> = meta["workspace_members"].as_array().map(|a| a.iter().filter_map(|m| m.as_str()).collect()).unwrap_or_default();
            // what is really compiled: walk the dependencies from Tern's crates, leaving out
            // dev-dependencies (tests only)
            let nodes: std::collections::HashMap<&str, &serde_json::Value> =
                meta["resolve"]["nodes"].as_array().into_iter().flatten().filter_map(|n| Some((n["id"].as_str()?, n))).collect();
            let mut used: std::collections::HashSet<&str> = members.iter().copied().collect();
            let mut todo: Vec<&str> = members.clone();
            while let Some(id) = todo.pop() {
                for d in nodes.get(id).and_then(|n| n["deps"].as_array()).into_iter().flatten() {
                    let dev_only = d["dep_kinds"].as_array().is_some_and(|k| !k.is_empty() && k.iter().all(|k| k["kind"].as_str() == Some("dev")));
                    if let (false, Some(pkg)) = (dev_only, d["pkg"].as_str()) {
                        if used.insert(pkg) {
                            todo.push(pkg);
                        }
                    }
                }
            }
            for p in meta["packages"].as_array().into_iter().flatten() {
                let id = p["id"].as_str().unwrap_or("");
                if members.contains(&id) || !used.contains(id) {
                    continue;
                }
                let s = |k: &str| p[k].as_str().unwrap_or("").to_string();
                let link = if !s("repository").is_empty() { s("repository") } else { s("homepage") };
                crates.push((s("name"), s("version"), if s("license").is_empty() { "see crate".into() } else { s("license") }, link));
            }
        }
    }
    crates.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()).then(a.1.cmp(&b.1)));
    crates.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
    let dest = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("crates.rs");
    let mut f = std::fs::File::create(dest).unwrap();
    writeln!(f, "/// (name, version, licence, link) of every crate Tern is built from.").unwrap();
    writeln!(f, "pub static CRATES: &[(&str, &str, &str, &str)] = &[").unwrap();
    for (n, v, l, r) in crates {
        writeln!(f, "    ({n:?}, {v:?}, {l:?}, {r:?}),").unwrap();
    }
    writeln!(f, "];").unwrap();
}
