//! Context definitions: named sets of file globs.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Roots to scan when resolving globs and running free-text searches.
    pub roots: Vec<PathBuf>,
    #[serde(default = "default_budget")]
    pub token_budget: usize,
    #[serde(default = "default_true")]
    pub clipboard: bool,
    #[serde(default = "default_true")]
    pub line_numbers: bool,
    #[serde(default)]
    pub contexts: Vec<ContextDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextDef {
    pub name: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub description: String,
}

fn default_budget() -> usize {
    12_000
}
fn default_true() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/sazozm"));
        Self {
            roots: vec![
                home.join(".configs/nixos-merged"),
                home.join("Projects"),
                home.join("Just"),
                home.join("Notes"),
            ],
            token_budget: default_budget(),
            clipboard: true,
            line_numbers: true,
            contexts: vec![
                ContextDef {
                    name: "solara".into(),
                    description: "The adaptive desktop copilot".into(),
                    files: vec![
                        "solara/**/*.rs".into(),
                        "solara/Cargo.toml".into(),
                        "solara/config/config.toml".into(),
                        "modules/features/solara.nix".into(),
                    ],
                },
                ContextDef {
                    name: "mnemos".into(),
                    description: "Note capture and recall".into(),
                    files: vec![
                        "mnemos/**/*.rs".into(),
                        "mnemos/Cargo.toml".into(),
                        "modules/features/mnemos.nix".into(),
                    ],
                },
                ContextDef {
                    name: "wm".into(),
                    description: "mango / Serpantinum / which-key".into(),
                    files: vec![
                        "modules/features/mango.nix".into(),
                        "modules/features/serpantinum.nix".into(),
                        "modules/desktop/which-key.nix".into(),
                        "modules/desktop/umbriel.nix".into(),
                    ],
                },
                ContextDef {
                    name: "nixos".into(),
                    description: "Top-level flake and shared options".into(),
                    files: vec![
                        "flake.nix".into(),
                        "modules/options.nix".into(),
                        "modules/preferences.nix".into(),
                        "modules/home/default.nix".into(),
                        "home/user/fish.nix".into(),
                    ],
                },
            ],
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                dirs::home_dir()
                    .unwrap_or_else(|| PathBuf::from("/home/sazozm"))
                    .join(".config")
            })
            .join("ctx/config.toml")
    }

    pub fn load() -> Result<Self> {
        let path = Self::path();
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        toml::from_str(&raw).with_context(|| format!("invalid TOML in {}", path.display()))
    }

    pub fn to_toml(&self) -> Result<String> {
        toml::to_string_pretty(self).context("cannot serialize config")
    }

    pub fn definition(&self, name: &str) -> Option<&ContextDef> {
        self.contexts.iter().find(|c| c.name == name)
    }

    pub fn state_dir() -> PathBuf {
        std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                dirs::home_dir()
                    .unwrap_or_else(|| PathBuf::from("/home/sazozm"))
                    .join(".local/state")
            })
            .join("ctx")
    }
}

/// Minimal glob matcher: `**`, `*` and `?`. No crate needed.
pub fn glob_match(pattern: &str, path: &str) -> bool {
    fn go(p: &[u8], s: &[u8]) -> bool {
        if p.is_empty() {
            return s.is_empty();
        }
        if p.starts_with(b"**") {
            let rest = &p[2..];
            for i in 0..=s.len() {
                if go(rest, &s[i..]) {
                    return true;
                }
            }
            return false;
        }
        match p[0] {
            b'*' => {
                for i in 0..=s.len() {
                    if s[..i].contains(&b'/') {
                        break;
                    }
                    if go(&p[1..], &s[i..]) {
                        return true;
                    }
                }
                false
            }
            b'?' => !s.is_empty() && s[0] != b'/' && go(&p[1..], &s[1..]),
            c => !s.is_empty() && s[0] == c && go(&p[1..], &s[1..]),
        }
    }
    go(pattern.as_bytes(), path.as_bytes())
}

/// Resolve a context's globs against all configured roots.
pub fn resolve_files(cfg: &Config, patterns: &[String]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for root in &cfg.roots {
        let Ok(entries) = walkdir(root) else {
            continue;
        };
        for path in entries {
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .to_string();
            if patterns.iter().any(|p| glob_match(p, &relative))
                && path.is_file()
                && !out.contains(&path)
            {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

fn walkdir(root: &Path) -> Result<Vec<PathBuf>> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if depth > 6 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if matches!(
                    name.as_str(),
                    ".git"
                        | "target"
                        | "node_modules"
                        | ".direnv"
                        | "result"
                        | "__pycache__"
                        | "build"
                        | "CMakeFiles"
                        | ".cache"
                ) || name.starts_with('.')
                {
                    continue;
                }
                walk(&path, depth + 1, out);
            } else {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, 0, &mut out);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_semantics() {
        assert!(glob_match("**/*.rs", "crates/solara/src/main.rs"));
        assert!(glob_match("*.nix", "flake.nix"));
        assert!(!glob_match("*.nix", "modules/default.nix"));
        assert!(glob_match("modules/**/*.nix", "modules/features/mango.nix"));
    }

    #[test]
    fn defaults_are_serialisable() {
        let cfg = Config::default();
        let text = cfg.to_toml().unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.token_budget, cfg.token_budget);
        assert_eq!(back.contexts.len(), cfg.contexts.len());
    }
}
