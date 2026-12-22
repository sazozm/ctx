//! ctx — find the right files, pack them, paste them once.

mod config;
mod pack;
mod rank;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use config::Config;
use std::path::PathBuf;
use std::process::Command as Process;

#[derive(Parser, Debug)]
#[command(
    name = "ctx",
    version = "0.1.0",
    about = "Pack the right files into an AI context"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// List configured contexts
    List,
    /// List files resolved for a context
    Files { name: String },
    /// Rank files across all roots by query
    Find {
        query: Vec<String>,
        #[arg(long, default_value = "20")]
        limit: usize,
    },
    /// Pack a context or a query into the clipboard
    Pack {
        target: Vec<String>,
        #[arg(long)]
        no_clip: bool,
        #[arg(long)]
        max_tokens: Option<usize>,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Show files changed since the last pack
    Diff,
    /// Check roots, globs and tools
    Doctor,
    /// Show or create the config file
    Config {
        #[arg(long)]
        print: bool,
        #[arg(long)]
        init: bool,
        #[arg(long)]
        force: bool,
    },
}

fn main() {
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    if let Err(error) = real_main() {
        eprintln!("ctx: {error:#}");
        std::process::exit(1);
    }
}

fn real_main() -> Result<()> {
    let cli = Cli::parse();
    let cfg = match &cli.command {
        Command::Config { .. } => Config::default(),
        _ => Config::load()?,
    };

    match cli.command {
        Command::List => {
            for def in &cfg.contexts {
                let files = config::resolve_files(&cfg, &def.files);
                let bytes: u64 = files
                    .iter()
                    .filter_map(|p| std::fs::metadata(p).ok())
                    .map(|m| m.len())
                    .sum();
                println!(
                    " {:<10} {:>4} files {:>8} KB  {}",
                    def.name,
                    files.len(),
                    bytes / 1024,
                    def.description
                );
            }
            Ok(())
        }
        Command::Files { name } => {
            let def = cfg
                .definition(&name)
                .with_context(|| format!("unknown context '{name}'"))?;
            for path in config::resolve_files(&cfg, &def.files) {
                println!("{}", path.display());
            }
            Ok(())
        }
        Command::Find { query, limit } => {
            let hits = rank::find(&cfg, &query.join(" "), limit);
            if hits.is_empty() {
                println!("nothing found for '{}'", query.join(" "));
            }
            for hit in hits {
                println!(
                    "{:>6.1}  {:22} {}",
                    hit.score,
                    hit.reason,
                    hit.path.display()
                );
            }
            Ok(())
        }
        Command::Pack {
            target,
            no_clip,
            max_tokens,
            out,
        } => {
            let query = target.join(" ");
            let files = if let Some(def) = cfg.definition(&query) {
                config::resolve_files(&cfg, &def.files)
            } else {
                rank::find(&cfg, &query, 12)
                    .into_iter()
                    .map(|h| h.path)
                    .collect()
            };
            if files.is_empty() {
                bail!("no files matched '{query}'");
            }
            let budget = max_tokens.unwrap_or(cfg.token_budget);
            let (text, used, included) = pack::build(&files, budget, cfg.line_numbers);
            if let Some(path) = out {
                std::fs::write(&path, &text)?;
                println!(
                    "wrote {} ({} files, ~{} tokens)",
                    path.display(),
                    included,
                    used
                );
            } else {
                print!("{text}");
            }
            pack::publish(&cfg, &files, &text, no_clip)?;
            if cfg.clipboard && !no_clip {
                eprintln!("ctx: {included} files, ~{used} tokens → clipboard");
            } else {
                eprintln!(
                    "ctx: {included} files, ~{used} tokens → {}",
                    pack::last_text_path().display()
                );
            }
            Ok(())
        }
        Command::Diff => {
            let changed = pack::changed_since_last_pack();
            if changed.is_empty() {
                println!("no changes since the last pack");
            }
            for path in changed {
                println!("{}", path.display());
            }
            Ok(())
        }
        Command::Doctor => {
            for root in &cfg.roots {
                println!(
                    "root {:55} {}",
                    root.display(),
                    if root.exists() { "ok" } else { "missing" }
                );
            }
            for def in &cfg.contexts {
                let files = config::resolve_files(&cfg, &def.files);
                println!("context {:12} {:>4} files", def.name, files.len());
            }
            let available = Process::new("sh")
                .arg("-c")
                .arg("command -v wl-copy")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            println!("wl-copy      {}", if available { "ok" } else { "missing" });
            println!("last pack    {}", pack::last_text_path().display());
            Ok(())
        }
        Command::Config { print, init, force } => {
            if init {
                let path = Config::path();
                if path.exists() && !force {
                    bail!("{} already exists — pass --force", path.display());
                }
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&path, Config::default().to_toml()?)?;
                println!("wrote {}", path.display());
                return Ok(());
            }
            if print {
                print!("{}", Config::default().to_toml()?);
                return Ok(());
            }
            println!("{}", Config::path().display());
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_pack_and_find() {
        assert!(matches!(
            Cli::try_parse_from(["ctx", "pack", "solara", "--no-clip"])
                .unwrap()
                .command,
            Command::Pack { .. }
        ));
        assert!(matches!(
            Cli::try_parse_from(["ctx", "find", "mango", "bind"])
                .unwrap()
                .command,
            Command::Find { .. }
        ));
    }
}
