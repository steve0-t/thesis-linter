mod loader;
mod model;
mod rules;
use clap::{Parser, Subcommand, ValueEnum};
use model::*;
use rules::{Context, RULES};
use serde::Serialize;
use std::{fs, path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(version, about = "Check a LaTeX thesis against an academic policy")]
struct Cli {
    #[command(subcommand)]
    command: Action,
}
#[derive(Subcommand)]
enum Action {
    /// Analyze a root LaTeX document and its included chapters
    Check {
        root: PathBuf,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        pdf: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
        #[arg(long, value_enum, default_value = "warning")]
        fail_on: Severity,
        #[arg(long)]
        require_complete: bool,
    },
    /// Display the catalog entry for a rule
    Explain { id: String },
}
#[derive(Clone, ValueEnum)]
enum Format {
    Text,
    Json,
}
#[derive(Serialize)]
struct Report {
    inputs: Vec<Finding>,
    rules: Vec<rules::ResultRow>,
}
fn run() -> Result<bool, String> {
    match Cli::parse().command {
        Action::Explain { id } => {
            let rule = RULES
                .iter()
                .find(|r| r.id == id)
                .ok_or_else(|| format!("Unknown rule {id}"))?;
            print!(
                "{}\nRequired inputs include {}.\n",
                rule.explanation, rule.inputs
            );
            Ok(false)
        }
        Action::Check {
            root,
            config,
            pdf,
            format,
            fail_on,
            require_complete,
        } => {
            let policy: Policy = if let Some(path) = config {
                let text =
                    fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
            } else {
                Default::default()
            };
            for id in policy.severity.keys() {
                if !RULES.iter().any(|r| r.id == id) {
                    return Err(format!("Unknown rule {id}"));
                }
            }
            if let Some([a, b]) = policy.page_range
                && (a == 0 || a > b)
            {
                return Err("page_range requires 1 <= start <= end".into());
            }
            if !root.is_file() {
                return Err(format!("Cannot open root document {}", root.display()));
            }
            let doc = loader::load(&root, &policy);
            let context = Context {
                doc: &doc,
                policy: &policy,
                root: Location::beginning(root),
                pdf: pdf.as_deref(),
            };
            let rules = RULES.iter().filter_map(|r| r.check(&context)).collect();
            let report = Report {
                inputs: doc.inputs,
                rules,
            };
            let fail = report.rules.iter().any(|r| {
                (require_complete && !r.complete)
                    || (fail_on != Severity::Off
                        && r.status == "violation"
                        && r.severity >= fail_on)
            });
            match format {
                Format::Json => println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
                ),
                Format::Text => {
                    for f in &report.inputs {
                        print_finding("input", f)
                    }
                    for r in &report.rules {
                        println!(
                            "{} {:?} {}{}{}",
                            r.id,
                            r.severity,
                            r.status,
                            r.observed.map_or(String::new(), |n| format!(" ({n})")),
                            if !r.complete && r.status == "violation" {
                                " (partial)"
                            } else {
                                ""
                            }
                        );
                        if let Some(reason) = &r.reason {
                            println!("  {reason}")
                        }
                        for f in &r.findings {
                            print_finding(r.id, f)
                        }
                    }
                }
            }
            Ok(fail)
        }
    }
}
fn print_finding(id: &str, f: &Finding) {
    println!(
        "{}:{}:{} [{id}] {} {}",
        f.location.path.display(),
        f.location.line,
        f.location.column,
        f.message,
        f.suggestion
    )
}
fn main() -> ExitCode {
    match run() {
        Ok(fail) => ExitCode::from(fail as u8),
        Err(e) => {
            eprintln!("{}", e);
            ExitCode::from(2)
        }
    }
}
