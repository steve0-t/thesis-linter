use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Project(PathBuf);
impl Project {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "thesis-lint-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn file(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap()
    }
    fn check(&self, args: &[&str]) -> (i32, Value) {
        let out = Command::new(env!("CARGO_BIN_EXE_thesis-lint"))
            .current_dir(&self.0)
            .args([
                "check",
                "main.tex",
                "--config",
                "profile.toml",
                "--format",
                "json",
            ])
            .args(args)
            .output()
            .unwrap();
        (
            out.status.code().unwrap(),
            serde_json::from_slice(&out.stdout)
                .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr))),
        )
    }
}
impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}
fn row<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["rules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == id)
        .unwrap()
}

#[test]
fn tl302_cross_chapter_and_partial_evidence() {
    let p = Project::new();
    p.file("profile.toml", "[severity]\nTL302='info'");
    p.file("main.tex", r"\input{method}\include{discussion}");
    p.file(
        "method.tex",
        "é\n  \\begin{figure*}\\caption{See \\ref{object}}\\label{object}\\end{figure*}",
    );
    p.file("discussion.tex", r"See \emph{Figure~\cref{other,object}}.");
    assert_eq!(row(&p.check(&[]).1, "TL302")["status"], "passed");
    p.file("discussion.tex", r"% \ref{object}");
    let (code, r) = p.check(&["--fail-on", "info"]);
    assert_eq!(code, 1);
    let f = &row(&r, "TL302")["findings"][0];
    assert_eq!(
        (&f["path"], &f["line"], &f["column"]),
        (&Value::from("method.tex"), &Value::from(2), &Value::from(3))
    );
    fs::remove_file(p.0.join("discussion.tex")).unwrap();
    let (code, r) = p.check(&["--require-complete"]);
    assert_eq!(code, 1);
    assert_eq!(row(&r, "TL302")["status"], "unevaluated");
    assert_eq!(r["inputs"].as_array().unwrap().len(), 1);
}

#[test]
fn catalog_examples() {
    let p = Project::new();
    p.file("refs.bib", "@book{a,title={A}}\n@article{b,title={B}}");
    p.file(
        "profile.toml",
        "min_sources=2\nmin_words=3\nmin_characters=5\nallowed_citations=['textcite','parencite']",
    );
    for id in [
        "TL101", "TL102", "TL103", "TL201", "TL202", "TL301", "TL302", "TL303",
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_thesis-lint"))
            .args(["explain", id])
            .output()
            .unwrap();
        let entry = String::from_utf8(out.stdout).unwrap();
        let bodies: Vec<_> = entry
            .split("```tex\n")
            .skip(1)
            .map(|s| s.split("```").next().unwrap())
            .collect();
        assert_eq!(bodies.len(), 2);
        for (body, status) in bodies.into_iter().zip(["violation", "passed"]) {
            p.file(
                "main.tex",
                &format!(
                    "\\addbibresource{{refs.bib}}\n\\begin{{document}}\n{body}\\end{{document}}"
                ),
            );
            assert_eq!(row(&p.check(&[]).1, id)["status"], status, "{id} {body}");
        }
    }
}

#[test]
fn repeated_includes_unicode_and_excluded_content() {
    let p = Project::new();
    p.file(
        "profile.toml",
        "min_words=9\nmin_characters=20\ncount_whitespace=true\n[aliases]\nstrong='emph'",
    );
    p.file(
        "main.tex",
        r"\title{Skip}\begin{document}\input{x} \input{x}\end{document}",
    );
    p.file("x.tex","\\section{Skip}\\strong{Cafe\u{301}} x $z$ \\verb|skip|\n% comment\n\\begin{figure}\\caption{Skip}\\end{figure}");
    let r = p.check(&[]).1;
    assert_eq!(row(&r, "TL201")["observed"], 4);
    assert_eq!(row(&r, "TL202")["observed"], 13);
}

#[test]
fn unavailable_inputs_and_cycle() {
    let p = Project::new();
    p.file("profile.toml", "min_sources=3\nmin_pages=2");
    p.file("main.tex",r"\input{x}\bibliography{absent}\cite{unknown}\begin{thebibliography}{9}\end{thebibliography}");
    p.file("x.tex", r"\input{main}");
    let (code, r) = p.check(&["--require-complete"]);
    assert_eq!(code, 1);
    for id in ["TL101", "TL102", "TL203"] {
        assert_eq!(row(&r, id)["status"], "unevaluated");
    }
    assert_eq!(r["inputs"].as_array().unwrap().len(), 3);
}

#[test]
fn physical_page_ranges() {
    let p = Project::new();
    p.file("main.tex", "A thesis.");
    fs::write(p.0.join("pages.pdf"), include_bytes!("two-pages.pdf")).unwrap();
    for (range, status, n) in [
        ("[1,2]", "passed", 2),
        ("[2,2]", "violation", 1),
        ("[1,3]", "unevaluated", 0),
    ] {
        p.file("profile.toml", &format!("min_pages=2\npage_range={range}"));
        let r = p.check(&["--pdf", "pages.pdf"]).1;
        let page = row(&r, "TL203");
        assert_eq!(page["status"], status, "{page}");
        if n > 0 {
            assert_eq!(page["observed"], n);
        }
    }
}

#[test]
fn body_scope_aliases_and_missing_bibliography() {
    let p = Project::new();
    p.file("profile.toml","main_matter_only=true\nmin_sources=3\nmin_words=1\nallowed_citations=['source']\n[aliases]\nsource='parencite'\nsee='ref'");
    p.file(
        "main.tex",
        r"\begin{document}\frontmatter\cite{skip}\mainmatter\input chapter.tex
\appendix\cite{skip}\end{document}",
    );
    p.file("chapter.tex",r"\begin{figure}\label{x}\end{figure} Discuss \see{x}. \source[see][p. 1]{a}\bibliography{missing}");
    let r = p.check(&[]).1;
    for id in ["TL101", "TL102"] {
        assert_eq!(row(&r, id)["status"], "unevaluated")
    }
    for id in ["TL103", "TL201", "TL301", "TL302"] {
        assert_eq!(row(&r, id)["status"], "passed")
    }
}
#[test]
fn subfigures_math_and_code_do_not_supply_prose_references() {
    let p = Project::new();
    p.file("profile.toml", "min_words=10");
    p.file(
        "main.tex",
        r"\begin{figure}\begin{subfigure}{3cm}\label{sub}\end{subfigure}\end{figure}
\begin{figure}\label{main}\end{figure}
$\ref{main}$ \verb|\ref{main}| \begin{verbatim}\ref{main}\end{verbatim}
\begin{flalign*} \ref{main} \end{flalign*}",
    );
    let r = p.check(&[]).1;
    for id in ["TL301", "TL302"] {
        assert_eq!(row(&r, id)["findings"].as_array().unwrap().len(), 1)
    }
    assert_eq!(row(&r, "TL201")["observed"], 0);
}
#[test]
fn malformed_source_and_computed_input() {
    let p = Project::new();
    p.file("profile.toml", "min_words=100");
    for text in [r"\input{\chaptername}", r"\emph{unfinished"] {
        p.file("main.tex", text);
        let (code, r) = p.check(&["--require-complete"]);
        assert_eq!(code, 1);
        assert!(!r["inputs"].as_array().unwrap().is_empty());
        assert_eq!(row(&r, "TL201")["status"], "unevaluated");
    }
}

#[test]
fn policy_changes_and_distinct_sources() {
    let p = Project::new();
    p.file("main.tex",r"\bibliography{refs}\begin{document}\citep[see][p. 2]{a,a}\cite{a}\nocite{b}\nocite{*}\end{document}");
    p.file("refs.bib", "@book{a,title={A}}\n@book{b,title={B}}");
    p.file("profile.toml", "min_sources=2\n[severity]\nTL101='error'");
    let (code, r) = p.check(&["--fail-on", "error"]);
    assert_eq!(code, 1);
    assert_eq!(row(&r, "TL101")["observed"], 1);
    p.file("profile.toml", "min_sources=1\n[severity]\nTL102='off'");
    let (code, r) = p.check(&["--require-complete"]);
    assert_eq!(code, 0);
    assert!(
        r["rules"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["id"] != "TL102")
    );
    p.file("profile.toml", "[severity]\nTL999='off'");
    let out = Command::new(env!("CARGO_BIN_EXE_thesis-lint"))
        .current_dir(&p.0)
        .args(["check", "main.tex", "--config", "profile.toml"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn configurable_text_scope() {
    let p = Project::new();
    p.file("main.tex", include_str!("fixtures/word-scope.tex"));
    for (flags, n) in [
        ("", 5),
        ("include_headings=true", 7),
        ("include_captions=true", 7),
        ("include_headings=true\ninclude_captions=true", 9),
    ] {
        p.file("profile.toml", &format!("min_words=1\n{flags}"));
        assert_eq!(row(&p.check(&[]).1, "TL201")["observed"], n);
    }
}
