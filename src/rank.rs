//! Free-text file ranking: name + content + how often you use it in fish.

use crate::config::Config;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() || ch == '_' || ch == '-' {
            cur.extend(ch.to_lowercase());
        } else if !cur.is_empty() {
            if cur.len() >= 3 {
                out.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    if cur.len() >= 3 {
        out.push(cur);
    }
    out
}

fn fish_history_counts() -> HashMap<String, usize> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/sazozm"));
    let candidates = [
        home.join(".local/share/fish/fish_history"),
        home.join(".config/fish/fish_history"),
    ];
    let mut counts = HashMap::new();
    for path in candidates {
        let Ok(raw) = std::fs::read_to_string(path) else {
            continue;
        };
        for line in raw.lines().filter(|l| l.starts_with("- cmd:")) {
            for word in line.split_whitespace() {
                let clean =
                    word.trim_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != '-');
                if clean.len() >= 3 {
                    *counts.entry(clean.to_lowercase()).or_default() += 1;
                }
            }
        }
    }
    counts
}

#[derive(Debug, Clone)]
pub struct Match {
    pub path: PathBuf,
    pub score: f64,
    pub reason: String,
}

pub fn find(cfg: &Config, query: &str, limit: usize) -> Vec<Match> {
    let terms = tokens(query);
    if terms.is_empty() {
        return Vec::new();
    }
    let counts = fish_history_counts();
    let files = crate::config::resolve_files(cfg, &["**/*".to_string()]);

    let mut hits: Vec<Match> = files
        .into_iter()
        .filter_map(|path| {
            let name = path.to_string_lossy().to_lowercase();
            let mut score = 0.0;
            let mut reasons = Vec::new();
            for term in &terms {
                if name.contains(term) {
                    score += 8.0;
                    reasons.push("name".to_string());
                }
            }
            let body = std::fs::read(&path)
                .ok()
                .map(|b| String::from_utf8_lossy(&b[..b.len().min(262_144)]).to_string())
                .unwrap_or_default();
            let body_tokens = tokens(&body);
            for term in &terms {
                let n = body_tokens.iter().filter(|t| *t == term).count();
                if n > 0 {
                    score += 2.0 * (n as f64).ln_1p();
                    reasons.push("content".to_string());
                }
            }
            // Frecency only breaks ties for files that actually matched the
            // query — otherwise every `nix` file would rank first.
            if score > 0.0 {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    if let Some(n) = counts.get(&stem.to_lowercase()) {
                        score += ((*n).min(40) as f64) * 0.4;
                        reasons.push(format!("fish×{n}"));
                    }
                }
            }
            if score <= 0.0 {
                return None;
            }
            reasons.sort();
            reasons.dedup();
            Some(Match {
                path,
                score,
                reason: reasons.join("+"),
            })
        })
        .collect();
    hits.sort_by(|a, b| b.score.total_cmp(&a.score));
    hits.truncate(limit);
    hits
}

pub fn token_count(text: &str) -> usize {
    text.chars().count() / 4 + 1
}

pub fn is_binary(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return true;
    };
    bytes.iter().take(1024).any(|b| *b == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenises_identifiers() {
        assert_eq!(tokens("solara/daemon.rs"), vec!["solara", "daemon"]);
    }

    #[test]
    fn budget_estimate() {
        assert_eq!(token_count("abcd"), 2);
    }
}
