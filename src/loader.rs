use crate::model::*;
use badness_parser::{
    ast::{self, AstNode},
    bib, parser,
    syntax::{SyntaxKind as K, SyntaxNode},
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

struct File {
    path: PathBuf,
    text: String,
    lines: Vec<usize>,
    tree: SyntaxNode,
    parse_errors: Vec<usize>,
}
impl File {
    fn at(&self, range: std::ops::Range<usize>) -> Location {
        let offset = range.start;
        let line = self.lines.partition_point(|&start| start <= offset);
        Location {
            path: self.path.clone(),
            byte_range: [offset, range.end],
            line,
            column: self.text[self.lines[line - 1]..offset].chars().count() + 1,
        }
    }
}
#[derive(Clone, Copy)]
struct Scope {
    body: bool,
    text: bool,
    references: bool,
    float: Option<usize>,
}
struct Loader<'a> {
    policy: &'a Policy,
    doc: Document,
    cache: HashMap<PathBuf, Rc<File>>,
    active: HashSet<PathBuf>,
    bibliographies: HashSet<PathBuf>,
    root_dir: PathBuf,
    main: bool,
}
pub fn load(root: &Path, policy: &Policy) -> Document {
    let mut loader = Loader {
        policy,
        doc: Document::default(),
        cache: HashMap::new(),
        active: HashSet::new(),
        bibliographies: HashSet::new(),
        root_dir: root.parent().unwrap_or(Path::new(".")).into(),
        main: !policy.main_matter_only,
    };
    let at = Location::beginning(root.into());
    loader.visit_file(
        root,
        &at,
        Scope {
            body: true,
            text: true,
            references: true,
            float: None,
        },
        true,
    );
    loader.doc.inputs.sort();
    loader.doc.inputs.dedup();
    loader.doc
}
impl Loader<'_> {
    fn issue(&mut self, at: &Location, msg: impl Into<String>, bib: bool) {
        if bib {
            self.doc.bib_incomplete = true
        } else {
            self.doc.source_incomplete = true
        }
        self.doc
            .inputs
            .push(at.finding(msg, "Check the input and rerun the analysis."));
    }
    fn visit_file(&mut self, path: &Path, at: &Location, mut scope: Scope, root: bool) {
        let id = fs::canonicalize(path).unwrap_or_else(|_| path.into());
        if !self.active.insert(id.clone()) {
            self.issue(at, format!("Include cycle at {}", path.display()), false);
            if let Some(i) = scope.float {
                self.doc.floats[i].incomplete = true
            }
            return;
        }
        let file = if let Some(file) = self.cache.get(&id) {
            Some(file.clone())
        } else {
            match fs::read_to_string(path) {
                Ok(text) => {
                    let parsed = parser::parse(&text);
                    let lines = std::iter::once(0)
                        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
                        .collect();
                    let file = Rc::new(File {
                        path: path.into(),
                        text,
                        lines,
                        tree: parsed.syntax(),
                        parse_errors: parsed.errors.iter().map(|e| e.start).collect(),
                    });
                    for e in parsed.errors {
                        self.issue(&file.at(e.start..e.end), e.message, false)
                    }
                    self.cache.insert(id.clone(), file.clone());
                    Some(file)
                }
                Err(e) => {
                    self.issue(at, format!("Cannot read {}: {e}", path.display()), false);
                    if let Some(i) = scope.float {
                        self.doc.floats[i].incomplete = true
                    }
                    None
                }
            }
        };
        if let Some(file) = file {
            if (root || scope.body)
                && file
                    .tree
                    .descendants()
                    .filter_map(ast::Environment::cast)
                    .any(|e| e.name().as_deref() == Some("document"))
            {
                scope.body = false
            }
            self.walk(&file, &file.tree, scope);
        }
        self.active.remove(&id);
    }
    fn resolve(&self, file: &File, name: &str, ext: &str) -> PathBuf {
        let mut relative = PathBuf::from(name);
        if relative.extension().is_none() {
            relative.set_extension(ext);
        }
        let root = self.root_dir.join(&relative);
        if root.exists() {
            root
        } else {
            file.path.parent().unwrap_or(Path::new(".")).join(relative)
        }
    }
    fn bibliography(&mut self, path: &Path, at: &Location) {
        if !self.bibliographies.insert(path.into()) {
            return;
        }
        match fs::read_to_string(path) {
            Ok(text) => {
                let parsed = bib::parse(&text);
                for e in &parsed.errors {
                    self.issue(
                        at,
                        format!("{} at byte {}: {}", path.display(), e.start, e.message),
                        true,
                    )
                }
                for node in parsed
                    .syntax()
                    .children()
                    .filter(|n| n.kind() == bib::syntax::SyntaxKind::ENTRY)
                {
                    if let Some((key, _)) = bib::ast::cite_key(&node) {
                        self.doc.entries.insert(key);
                    }
                }
            }
            Err(e) => self.issue(at, format!("Cannot read {}: {e}", path.display()), true),
        }
    }
    fn walk(&mut self, file: &File, node: &SyntaxNode, mut scope: Scope) {
        match node.kind() {
            K::ENVIRONMENT => {
                let env = ast::Environment::cast(node.clone()).unwrap();
                let name = env.name().unwrap_or_default();
                let begin = env
                    .begin()
                    .and_then(|b| ast::control_word_range(b.syntax()))
                    .unwrap_or(node.text_range());
                let at = file.at(begin.into());
                match name.trim_end_matches('*') {
                    "document" => scope.body = true,
                    "thebibliography" => {
                        self.issue(&at, "Manual bibliography is unsupported", true);
                        return;
                    }
                    "figure" | "table" if scope.body && self.main => {
                        scope.float = Some(self.doc.floats.len());
                        self.doc.floats.push(Float {
                            at,
                            table: name.starts_with("table"),
                            labels: Default::default(),
                            incomplete: env.end().is_none()
                                || file.parse_errors.iter().any(|e| {
                                    std::ops::Range::<usize>::from(node.text_range()).contains(e)
                                }),
                        });
                        scope.text = false;
                        scope.references = false;
                    }
                    "verbatim" | "minted" | "lstlisting" | "equation" | "align" | "alignat"
                    | "flalign" | "eqnarray" | "gather" | "multline" | "math" | "displaymath"
                    | "tikzpicture" | "tabular" | "comment" => return,
                    "subfigure" | "subtable" | "minipage" => scope.float = None,
                    _ => {}
                }
            }
            K::COMMAND => {
                self.command(file, node, scope);
                return;
            }
            K::BEGIN | K::END | K::DOC_COMMENT | K::INLINE_MATH | K::DISPLAY_MATH | K::OPTIONAL => {
                return;
            }
            _ => {}
        }
        let mut children = node.children_with_tokens().peekable();
        while let Some(child) = children.next() {
            if let Some(n) = child.as_node() {
                // TeX also accepts a whitespace-delimited filename after a bare input.
                if n.kind() == K::COMMAND
                    && ast::command_name(n).as_deref() == Some("input")
                    && ast::nth_group(n, 0).is_none()
                {
                    while children
                        .next_if(|t| matches!(t.kind(), K::WHITESPACE | K::NEWLINE))
                        .is_some()
                    {}
                    if let Some(path) = children.next_if(|t| t.kind() == K::WORD) {
                        let path = self.resolve(file, path.as_token().unwrap().text(), "tex");
                        self.visit_file(&path, &file.at(n.text_range().into()), scope, false);
                        continue;
                    }
                }
                self.walk(file, n, scope)
            } else if scope.body && self.main && scope.text {
                let t = child.as_token().unwrap();
                match t.kind() {
                    K::COMMENT => {
                        children.next_if(|t| t.kind() == K::NEWLINE);
                    }
                    K::WORD | K::WHITESPACE | K::NEWLINE => self.doc.prose.push_str(t.text()),
                    K::TILDE => self.doc.prose.push(' '),
                    K::CONTROL_SYMBOL => match t.text() {
                        "\\%" | "\\&" | "\\_" | "\\#" | "\\$" | "\\{" | "\\}" => {
                            self.doc.prose.push_str(&t.text()[1..])
                        }
                        "\\ " | "\\\\" => self.doc.prose.push(' '),
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
    }
    fn command(&mut self, file: &File, node: &SyntaxNode, mut scope: Scope) {
        let at = file.at(ast::control_word_range(node)
            .unwrap_or(node.text_range())
            .into());
        let raw = ast::command_name(node).unwrap_or_default();
        let name = self
            .policy
            .aliases
            .get(raw.as_str())
            .map_or(raw.as_str(), String::as_str);
        let value = ast::nth_group_text(node, 0).map(|raw| {
            if raw.contains('%') {
                raw.split_inclusive('\n')
                    .map(|line| line.split_once('%').map_or(line, |(text, _)| text))
                    .collect::<String>()
            } else {
                raw.to_string()
            }
        });
        let literal = value.as_deref().unwrap_or("").trim();
        let body = scope.body && self.main;
        match name {
            "mainmatter" => self.main = true,
            "appendix" | "frontmatter" | "backmatter" if self.policy.main_matter_only => {
                self.main = false
            }
            "input" | "include" | "bibliography" | "addbibresource" => {
                let bib = matches!(name, "bibliography" | "addbibresource");
                if literal.is_empty()
                    || literal.contains(['\\', '#', '$'])
                    || literal.contains("://")
                {
                    self.issue(
                        &at,
                        format!("Expected a literal local path for \\{raw}"),
                        bib,
                    );
                    if !bib && let Some(i) = scope.float {
                        self.doc.floats[i].incomplete = true
                    }
                    return;
                }
                let paths = if name == "bibliography" {
                    literal.split(',').collect::<Vec<_>>()
                } else {
                    vec![literal]
                };
                for part in paths {
                    let path = self.resolve(file, part.trim(), if bib { "bib" } else { "tex" });
                    if bib {
                        self.bibliography(&path, &at)
                    } else {
                        self.visit_file(&path, &at, scope, false)
                    }
                }
            }
            "label" if body => {
                if let Some(i) = scope.float {
                    if literal.is_empty() {
                        self.doc.floats[i].incomplete = true;
                        self.doc.inputs.push(at.finding(
                            "Expected a literal float label",
                            "Supply a literal label for reference resolution.",
                        ));
                    } else {
                        self.doc.floats[i].labels.insert(literal.into());
                    }
                }
            }
            "ref" | "pageref" | "autoref" | "cref" | "Cref" | "eqref"
                if body && scope.references =>
            {
                if literal.is_empty() {
                    self.doc.refs_incomplete = true;
                    self.doc.inputs.push(at.finding(
                        "Expected a literal reference key",
                        "Supply a literal label for reference resolution.",
                    ))
                }
                self.doc
                    .refs
                    .extend(literal.split(',').map(|s| s.trim().to_owned()));
            }
            "nocite" | "cite" | "citep" | "citet" | "parencite" | "textcite" | "autocite"
            | "footcite" | "supercite" | "citeauthor" | "citeyear"
                if body && scope.references =>
            {
                if literal.is_empty() {
                    self.doc.citations_incomplete = true;
                    self.doc.inputs.push(at.finding(
                        "Expected literal citation keys",
                        "Supply literal keys for bibliography resolution.",
                    ))
                }
                self.doc.citations.push(Citation {
                    at,
                    command: raw.to_string(),
                    counted: name != "nocite",
                    keys: literal
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !(s.is_empty() || name == "nocite" && *s == "*"))
                        .map(String::from)
                        .collect(),
                });
            }
            "caption" | "chapter" | "section" | "subsection" | "subsubsection" | "part"
            | "paragraph"
                if body =>
            {
                scope.text = if name == "caption" {
                    self.policy.include_captions
                } else {
                    self.policy.include_headings
                };
                scope.references = false;
                self.doc.prose.push(' ');
                if let Some(group) = ast::nth_group(node, 0) {
                    self.walk(file, &group, scope)
                }
                self.doc.prose.push(' ');
            }
            "emph" | "textbf" | "textit" | "texttt" | "textrm" | "textsf" | "underline"
            | "mbox" => {
                if let Some(group) = ast::nth_group(node, 0) {
                    self.walk(file, &group, scope)
                }
            }
            _ => {}
        }
    }
}
