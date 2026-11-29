use crate::model::*;
use serde::Serialize;
use std::{collections::BTreeSet, path::Path, process::Command};
use unicode_segmentation::UnicodeSegmentation;

pub struct Context<'a> {
    pub doc: &'a Document,
    pub policy: &'a Policy,
    pub root: Location,
    pub pdf: Option<&'a Path>,
}
#[derive(Serialize)]
pub struct ResultRow {
    pub id: &'static str,
    pub severity: Severity,
    pub status: &'static str,
    pub complete: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observed: Option<usize>,
    pub findings: Vec<Finding>,
}
struct Evaluation {
    reason: Option<String>,
    findings: Vec<Finding>,
    complete: bool,
    observed: Option<usize>,
}
impl Evaluation {
    fn finish(mut self, id: &'static str, severity: Severity) -> ResultRow {
        self.findings.sort();
        self.findings.dedup();
        let status = if !self.findings.is_empty() {
            "violation"
        } else if self.complete {
            "passed"
        } else {
            "unevaluated"
        };
        ResultRow {
            id,
            severity,
            reason: self.reason,
            status,
            complete: self.complete,
            observed: self.observed,
            findings: self.findings,
        }
    }
}
pub struct Rule {
    pub id: &'static str,
    pub default_severity: Severity,
    pub inputs: &'static str,
    pub explanation: &'static str,
    evaluate: fn(&Context) -> Option<Evaluation>,
}
impl Rule {
    pub fn check(&self, c: &Context) -> Option<ResultRow> {
        let severity = c
            .policy
            .severity
            .get(self.id)
            .copied()
            .unwrap_or(self.default_severity);
        if severity == Severity::Off {
            return None;
        }
        (self.evaluate)(c).map(|r| r.finish(self.id, severity))
    }
}
fn minimum(
    c: &Context,
    min: usize,
    n: usize,
    unit: &str,
    complete: bool,
    action: &str,
) -> Evaluation {
    let findings = if complete && n < min {
        vec![
            c.root
                .finding(format!("Observed {n} {unit}, minimum {min}."), action),
        ]
    } else {
        vec![]
    };
    Evaluation {
        reason: None,
        findings,
        complete: complete || n >= min,
        observed: Some(n),
    }
}
fn sources(c: &Context) -> Option<Evaluation> {
    let keys: BTreeSet<_> = c
        .doc
        .citations
        .iter()
        .filter(|cit| cit.counted)
        .flat_map(|cit| &cit.keys)
        .filter(|k| c.doc.entries.contains(*k))
        .collect();
    Some(minimum(
        c,
        c.policy.min_sources?,
        keys.len(),
        "distinct cited sources",
        !c.doc.source_incomplete && !c.doc.bib_incomplete && !c.doc.citations_incomplete,
        "Discuss and cite additional relevant sources.",
    ))
}
fn unknown(c: &Context) -> Option<Evaluation> {
    let mut findings = vec![];
    let resources_known = !c.doc.bib_incomplete && !c.doc.source_incomplete;
    let complete = resources_known && !c.doc.citations_incomplete;
    if resources_known {
        for cit in &c.doc.citations {
            for key in &cit.keys {
                if !c.doc.entries.contains(key) {
                    findings.push(cit.at.finding(
                        format!("Unknown citation key '{key}'."),
                        "Check the spelling or add the bibliography entry.",
                    ));
                }
            }
        }
    }
    Some(Evaluation {
        reason: None,
        findings,
        complete,
        observed: None,
    })
}
fn convention(c: &Context) -> Option<Evaluation> {
    let allowed = c.policy.allowed_citations.as_ref()?;
    let findings = c
        .doc
        .citations
        .iter()
        .filter(|cit| cit.counted && !allowed.contains(&cit.command))
        .map(|cit| {
            cit.at.finding(
                format!("Citation command \\{} is outside the profile.", cit.command),
                &format!(
                    "Choose a command that fits the sentence from {}.",
                    allowed.iter().cloned().collect::<Vec<_>>().join(", ")
                ),
            )
        })
        .collect();
    Some(Evaluation {
        reason: None,
        findings,
        complete: !c.doc.source_incomplete,
        observed: None,
    })
}
fn words(c: &Context) -> Option<Evaluation> {
    Some(minimum(
        c,
        c.policy.min_words?,
        c.doc.prose.unicode_words().count(),
        "estimated words",
        !c.doc.source_incomplete,
        "Expand the discussion in the body.",
    ))
}
fn chars(c: &Context) -> Option<Evaluation> {
    let min = c.policy.min_characters?;
    let n = c
        .doc
        .prose
        .split_whitespace()
        .map(|s| s.graphemes(true).count())
        .sum::<usize>();
    let spaces = if c.policy.count_whitespace {
        c.doc.prose.split_whitespace().count().saturating_sub(1)
    } else {
        0
    };
    Some(minimum(
        c,
        min,
        n + spaces,
        "estimated characters",
        !c.doc.source_incomplete,
        "Expand the discussion in the body.",
    ))
}
fn pdf_count(path: &Path) -> Result<usize, String> {
    let path = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let out = Command::new("pdfinfo")
        .env("LC_ALL", "C")
        .arg(path)
        .output()
        .map_err(|e| format!("Cannot run pdfinfo: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().into());
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("Pages:")?.trim().parse().ok())
        .ok_or_else(|| "Missing physical page count".into())
}
fn pages(c: &Context) -> Option<Evaluation> {
    let min = c.policy.min_pages?;
    let count = c
        .pdf
        .ok_or_else(|| "No PDF supplied".to_string())
        .and_then(pdf_count)
        .and_then(|n| match c.policy.page_range {
            None => Ok(n),
            Some([a, b]) if a >= 1 && a <= b && b <= n => Ok(b - a + 1),
            Some([a, b]) => Err(format!("Physical range {a}..{b} exceeds the {n}-page PDF")),
        });
    Some(match count {
        Ok(n) => minimum(
            c,
            min,
            n,
            "physical pages",
            true,
            "Review the page range and expand the thesis body.",
        ),
        Err(reason) => Evaluation {
            reason: Some(format!(
                "{reason}. Supply a current PDF and a valid physical range."
            )),
            findings: vec![],
            observed: None,
            complete: false,
        },
    })
}
fn floats(c: &Context, table: bool, labels_only: bool) -> Option<Evaluation> {
    let references_known = !c.doc.source_incomplete && !c.doc.refs_incomplete;
    let mut complete = if labels_only {
        !c.doc.source_incomplete
    } else {
        references_known
    };
    let mut findings = vec![];
    for f in c.doc.floats.iter().filter(|f| f.table == table) {
        if f.incomplete {
            complete = false;
            continue;
        }
        if labels_only {
            if f.labels.is_empty() {
                findings.push(f.at.finding(
                    "Figure has no figure-level label.",
                    "Add a label after the caption and refer to it in the prose.",
                ))
            }
        } else if (table || !f.labels.is_empty())
            && f.labels.is_disjoint(&c.doc.refs)
            && references_known
        {
            let kind = if table { "Table" } else { "Figure" };
            findings.push(f.at.finding(
                if f.labels.is_empty() {
                    format!("{kind} has no label for a body reference.")
                } else {
                    format!(
                        "{kind} '{}' has no reference in the body.",
                        f.labels.iter().cloned().collect::<Vec<_>>().join(", ")
                    )
                },
                "Discuss the float in the body using a reference to its label.",
            ));
        }
    }
    Some(Evaluation {
        reason: None,
        findings,
        complete,
        observed: None,
    })
}
macro_rules! rule {
    ($id:literal,$inputs:literal,$eval:expr) => {
        Rule {
            id: $id,
            default_severity: Severity::Warning,
            inputs: $inputs,
            explanation: include_str!(concat!("../catalog/", $id, ".md")),
            evaluate: $eval,
        }
    };
}
pub const RULES: &[Rule] = &[
    rule!("TL101", "body and bibliography", sources),
    rule!("TL102", "body and bibliography", unknown),
    rule!("TL103", "body", convention),
    rule!("TL201", "body prose", words),
    rule!("TL202", "body prose", chars),
    rule!("TL203", "compiled PDF", pages),
    rule!("TL301", "figure environments", |c| floats(c, false, true)),
    rule!("TL302", "figures and body references", |c| floats(
        c, false, false
    )),
    rule!("TL303", "tables and body references", |c| floats(
        c, true, false
    )),
];
