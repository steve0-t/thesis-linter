use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

#[derive(
    Debug, Clone, Copy, Default, Deserialize, Serialize, ValueEnum, PartialEq, Eq, PartialOrd, Ord,
)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Off,
    Info,
    #[default]
    Warning,
    Error,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    pub min_sources: Option<usize>,
    pub min_words: Option<usize>,
    pub min_characters: Option<usize>,
    pub min_pages: Option<usize>,
    pub page_range: Option<[usize; 2]>,
    pub count_whitespace: bool,
    pub include_headings: bool,
    pub include_captions: bool,
    pub main_matter_only: bool,
    pub allowed_citations: Option<BTreeSet<String>>,
    pub aliases: BTreeMap<String, String>,
    pub severity: BTreeMap<String, Severity>,
}

#[derive(Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Location {
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
    pub byte_range: [usize; 2],
}
#[derive(Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    #[serde(flatten)]
    pub location: Location,
    pub message: String,
    pub suggestion: String,
}
impl Location {
    pub fn beginning(path: PathBuf) -> Self {
        Self {
            path,
            line: 1,
            column: 1,
            byte_range: [0, 0],
        }
    }
    pub fn finding(&self, message: impl Into<String>, suggestion: &str) -> Finding {
        Finding {
            location: self.clone(),
            message: message.into(),
            suggestion: suggestion.into(),
        }
    }
}
pub struct Citation {
    pub at: Location,
    pub command: String,
    pub keys: Vec<String>,
    pub counted: bool,
}
pub struct Float {
    pub at: Location,
    pub table: bool,
    pub labels: BTreeSet<String>,
    pub incomplete: bool,
}
#[derive(Default)]
pub struct Document {
    pub prose: String,
    pub entries: BTreeSet<String>,
    pub citations: Vec<Citation>,
    pub refs: BTreeSet<String>,
    pub floats: Vec<Float>,
    pub inputs: Vec<Finding>,
    pub source_incomplete: bool,
    pub bib_incomplete: bool,
    pub refs_incomplete: bool,
    pub citations_incomplete: bool,
}
