//! Repository rules that used to be prose. Each rule carries its own reason.
use std::{fs, path::{Path, PathBuf}};

struct Rule { name: &'static str, why: &'static str, allow: &'static [&'static str], hit: fn(&str) -> bool }

const RULES: &[Rule] = &[
    Rule { name: "no-elevation", why: "The launcher runs as a standard user.", allow: &[],
        hit: |l| ["runas", "requireAdministrator", "highestAvailable"].iter().any(|w| l.contains(w)) },
    Rule { name: "no-input-injection", why: "The Ctrl hook only observes; Fynix never drives other apps.", allow: &[],
        hit: |l| ["SendInput", "keybd_event", "WriteProcessMemory", "CreateRemoteThread"].iter().any(|w| l.contains(w)) },
    Rule { name: "network-only-in-web", why: "Local queries stay local. Only src/web.rs may send requests.", allow: &["src/web.rs"],
        hit: |l| l.replace("reqwest::Url", "").contains("reqwest") || ["TcpStream", "UdpSocket"].iter().any(|w| l.contains(w)) },
    Rule { name: "private-paths", why: "File paths are private: write them to disk only while the user's disk cache setting (Settings.cache) is on. Once a new data file does that, add its source file to this allow list.",
        allow: &["core/src/cache.rs", "src/appearance.rs"],
        hit: |l| l.contains("data_file(") || l.contains("\"LOCALAPPDATA\"") },
    Rule { name: "colors-only-in-appearance", why: "Use Palette; colors come from assets/brand/tokens.json.", allow: &["src/appearance.rs"],
        hit: hex_color },
    Rule { name: "flat-surfaces", why: "No gradients, shadows or glow.", allow: &[],
        hit: |l| ["linear_gradient", ".shadow", "BoxShadow"].iter().any(|w| l.contains(w)) },
    Rule { name: "text-sizes", why: "Pixel text sizes are 18 (query), 16 (name) and 13 (metadata).", allow: &[],
        hit: |l| l.split("text_size(px(").skip(1).any(|r| !["18.", "16.", "13."].contains(&r.split(')').next().unwrap_or(""))) },
];

fn hex_color(line: &str) -> bool {
    ["0x", "#"].iter().any(|p| line.split(p).skip(1).any(|r| r.chars().take_while(char::is_ascii_hexdigit).count() == 6))
}

fn violations(file: &str, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim_start().starts_with("//")) {
        for rule in RULES.iter().filter(|r| !r.allow.contains(&file) && (r.hit)(line)) {
            found.push(format!("{file}:{}: {}: {}", n + 1, rule.name, rule.why));
        }
    }
    found
}

fn repo() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf() }

fn files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let (path, name) = (entry.path(), entry.file_name());
        let name = name.to_string_lossy();
        if entry.file_type().unwrap().is_dir() {
            if !name.starts_with('.') && name != "target" { files(&path, ext, out); }
        } else if name.ends_with(ext) { out.push(path); }
    }
}

#[test]
fn source_follows_repo_rules() {
    let (root, mut sources) = (repo(), Vec::new());
    for dir in ["src", "core/src", "cli/src"] { files(&root.join(dir), ".rs", &mut sources); }
    files(&root.join("assets"), ".rc", &mut sources);
    assert!(sources.len() > 5, "source files not found");
    let found: Vec<_> = sources.iter().flat_map(|p| {
        let name = p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        violations(&name, &fs::read_to_string(p).unwrap())
    }).collect();
    assert!(found.is_empty(), "\n{}", found.join("\n"));
}

#[test]
fn rules_catch_violations_and_pass_legitimate_code() {
    for (rule, bad) in [
        ("no-elevation", "verb(\"runas\")"), ("no-input-injection", "SendInput(1, p, n)"),
        ("network-only-in-web", "reqwest::blocking::get(u)"), ("private-paths", "cache::data_file(\"recents.bin\")"), ("colors-only-in-appearance", "rgb(0xff00aa)"),
        ("colors-only-in-appearance", "\"#ff00aa\""), ("flat-surfaces", ".shadow_md()"),
        ("text-sizes", ".text_size(px(14.))"),
    ] {
        let found = violations("src/x.rs", bad);
        assert!(found.len() == 1 && found[0].contains(rule), "{rule}: {found:?}");
    }
    for good in ["reqwest::Url::parse(raw)", "0x400", "0x{:08X}", "// rgb(0xff00aa)", ".text_size(px(13.))", ".w(px(12.))", "#[cfg(windows)]"] {
        assert!(violations("src/x.rs", good).is_empty(), "{good}");
    }
    assert!(violations("src/web.rs", "use reqwest::Client;").is_empty());
}

#[test]
fn search_core_and_cli_have_no_network_dependency() {
    for manifest in ["core/Cargo.toml", "cli/Cargo.toml"] {
        assert!(!fs::read_to_string(repo().join(manifest)).unwrap().contains("reqwest"), "{manifest}");
    }
}

#[test]
fn keyboard_hook_always_forwards_the_event() {
    let source = fs::read_to_string(repo().join("src/native.rs")).unwrap();
    let body = source.split("fn hook_proc").nth(1).expect("hook_proc").split("pub fn").next().unwrap();
    assert!(!body.contains("return"), "hook_proc must not return early");
    assert_eq!(body.matches("CallNextHookEx").count(), 1);
}

#[test]
fn icon_has_every_windows_size() {
    let ico = fs::read(repo().join("assets/brand/fynix.ico")).unwrap();
    let sizes: Vec<_> = (0..ico[4] as usize).map(|i| ico[6 + 16 * i]).collect();
    for size in [16, 24, 32, 48, 64, 128, 0] { assert!(sizes.contains(&size), "missing {size} (0 = 256)"); }
}

#[test]
fn markdown_links_resolve() {
    let (root, mut docs, mut dead) = (repo(), Vec::new(), Vec::new());
    files(&root, ".md", &mut docs);
    for doc in &docs {
        for link in fs::read_to_string(doc).unwrap().split("](").skip(1).filter_map(|r| r.split(')').next()) {
            let path = link.split('#').next().unwrap();
            if !path.is_empty() && !path.contains("://") && !doc.parent().unwrap().join(path).exists() {
                dead.push(format!("{}: {link}", doc.display()));
            }
        }
    }
    assert!(dead.is_empty(), "\n{}", dead.join("\n"));
}
