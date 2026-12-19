//! Build a bounded, line-numbered context blob and hand it to the clipboard.

use crate::config::Config;
use crate::rank::{is_binary, token_count};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Serialize, Deserialize, Default)]
struct PackState {
    hashes: HashMap<String, String>,
}

fn hash_file(path: &Path) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::fs::read(path)
        .unwrap_or_default()
        .hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn state_path() -> PathBuf {
    Config::state_dir().join("last-pack.json")
}

pub fn last_text_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    dir.join("ctx-last.md")
}

/// Render files with `N | line` prefixes until the token budget is exhausted.
pub fn build(files: &[PathBuf], budget: usize, line_numbers: bool) -> (String, usize, usize) {
    let mut out = String::new();
    let mut used = 0usize;
    let mut included = 0usize;
    for path in files {
        if is_binary(path) {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(path) else {
            continue;
        };
        let mut block = format!("\n════ {} ════\n", path.display());
        for (i, line) in raw.lines().enumerate() {
            let body = if line_numbers {
                format!("{:>4} | {}\n", i + 1, line)
            } else {
                format!("{line}\n")
            };
            if used + token_count(&body) > budget {
                block.push_str("… truncated by token budget\n");
                break;
            }
            used += token_count(&body);
            block.push_str(&body);
        }
        out.push_str(&block);
        included += 1;
    }
    (out, used, included)
}

pub fn publish(cfg: &Config, files: &[PathBuf], text: &str, no_clip: bool) -> Result<()> {
    let runtime = last_text_path();
    if let Some(parent) = runtime.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&runtime, text)?;

    let state_dir = Config::state_dir();
    std::fs::create_dir_all(&state_dir)?;
    let mut state: PackState = std::fs::read_to_string(state_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    state.hashes.clear();
    for path in files {
        state
            .hashes
            .insert(path.to_string_lossy().to_string(), hash_file(path));
    }
    std::fs::write(state_path(), serde_json::to_string_pretty(&state)?)?;

    if cfg.clipboard && !no_clip {
        let mut child = Command::new("wl-copy")
            .stdin(std::process::Stdio::piped())
            .spawn()
            .context("wl-copy not found — install it or pass --no-clip")?;
        if let Some(stdin) = child.stdin.as_mut() {
            use std::io::Write;
            stdin.write_all(text.as_bytes())?;
        }
        child.wait()?;
    }
    Ok(())
}

/// Files that changed since the last successful pack.
pub fn changed_since_last_pack() -> Vec<PathBuf> {
    let Ok(raw) = std::fs::read_to_string(state_path()) else {
        return Vec::new();
    };
    let Ok(state) = serde_json::from_str::<PackState>(&raw) else {
        return Vec::new();
    };
    state
        .hashes
        .into_iter()
        .filter(|(path, hash)| hash_file(Path::new(path)) != *hash)
        .map(|(path, _)| PathBuf::from(path))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_truncates_and_numbers_lines() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("a.rs");
        std::fs::write(&file, "one\ntwo\nthree\n").unwrap();
        let (text, used, count) = build(&[file], 8, true);
        assert_eq!(count, 1);
        assert!(text.contains("1 | one"));
        assert!(used <= 8);
    }
}
