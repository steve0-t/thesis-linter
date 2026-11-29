# Project Analysis for a Rust Linter for LaTeX Theses

Thesis authors can discover missing figure references, unresolved citations, or unmet length requirements late in the writing process. The project will build a Rust command-line linter that checks an entire LaTeX thesis and reports actionable findings while the document is being written. Each finding will have a stable rule ID that leads to a catalog entry explaining the problem, showing a corrected example, and describing the limits of the check.

## Related tools and project contribution

| Tool | Relevance to the project |
| --- | --- |
| ShellCheck | The main model for stable diagnostic IDs, short suggestions in the terminal, and a longer explanation with examples for each rule. Its machine-readable output and configurable rule suppression also inform the CLI design. [ShellCheck manual](https://github.com/koalaman/shellcheck/blob/master/shellcheck.1.md) · [Example rule SC2086](https://github.com/koalaman/shellcheck/wiki/SC2086) |
| ChkTeX | An established LaTeX linter and a baseline for general source conventions such as spacing before references. [ChkTeX manual](https://ctan.net/support/chktex/ChkTeX.pdf) |
| Badness | A Rust-based LaTeX linter that already checks undefined citations and unused labels across files. It provides a direct comparison for overlapping rules and a parser candidate. [Badness rule reference](https://badness.dev/reference/linter-rules) · [Badness architecture](https://badness.dev/development/architecture) |
| TeXcount | A reference for extracting and counting prose in LaTeX. It distinguishes body text, headings, and captions, which makes it useful for validating a counting policy on comparable inputs. [TeXcount manual](https://tug.ctan.org/support/texcount/doc/TeXcount.pdf) |

The thesis contribution is a configurable policy layer for academic requirements. It combines minimum thresholds, citation conventions, and a check that figures are discussed through references in the body text. Checking the figure environment as well as the reference index captures unlabeled figures and references that occur only in captions. The evaluation will measure how reliably the linter detects these issues across thesis templates and how often it has insufficient evidence to decide.

## Proposed scope

The CLI takes a root `.tex` file and follows literal `\input` and `\include` commands to analyze chapters together. It reads local `.bib` resources declared through `\bibliography` or `\addbibresource`. The initial command set covers common LaTeX, BibTeX, and BibLaTeX conventions, with explicit aliases for commands supplied by thesis templates. Checks that need pagination can use a separately supplied compiled PDF. Lua is embedded in LuaTeX. The Rust CLI can inspect source files independently of the engine that set the document. [LuaTeX project](https://www.luatex.org/) · [BibLaTeX manual](https://ctan.crest.fr/tex-archive/macros/latex/contrib/biblatex/doc/biblatex.pdf)

An institution or project configures minimum counts, accepted citation commands, text included in length measurements, and rule severity. Threshold checks activate when a policy supplies a value. The assignment specifies no institutional thresholds, so the analysis treats them as configuration inputs. Citation checks cover observable features such as key resolution and command usage. Judgments about whether a source supports a claim or whether a rendered bibliography fully conforms to a citation standard require human review or a separate assessment.

## Initial rule catalog

| ID | Anti-pattern | Detection and suggested action |
| --- | --- | --- |
| `TL101` | Too few cited sources | Count distinct bibliography entries resolved from recognized citations in the configured body. Repeated citations count once per entry and `\nocite` contributes zero. Report the observed count and the configured minimum. |
| `TL102` | Unknown citation key | Report the exact unresolved key when the bibliography resources have been loaded successfully. Suggest checking the spelling or adding the missing entry. |
| `TL103` | Citation command outside the configured convention | Compare recognized citation commands with the profile's allowed commands. For example, a profile can require `\textcite` or `\parencite` for citations where it disallows `\cite`. Let the author choose the command that fits the sentence. |
| `TL201` | Too few words | Count Unicode words in the prose extracted from the configured body and report the total as a source-based estimate. |
| `TL202` | Too few characters | Count Unicode grapheme clusters in the same extracted prose. The policy specifies whether whitespace counts. |
| `TL203` | Too few pages | Count physical pages in a supplied PDF for the current thesis revision. The policy can use the whole PDF or an explicitly supplied range of physical pages for the body. |
| `TL301` | Figure without a label | Report a `figure` or `figure*` that lacks a figure-level `\label`. Suggest adding a label after the caption and referring to it from the prose. |
| `TL302` | Figure never referenced in the body | Match figure labels to recognized references such as `\ref`, `\autoref`, and `\cref` in the body prose. References in captions and comments are outside this scope. |

Each catalog entry should include its trigger, rationale, problematic and corrected examples, configuration options, and known limitations. For `TL302`, a captioned figure with `\label{fig:pipeline}` and no reference in the body triggers a warning. A sentence such as `Figure~\ref{fig:pipeline} shows the three processing stages.` satisfies the rule. The analyzer identifies figures by their environment, without requiring a `fig:` label prefix. [Cleveref package documentation](https://ctan.org/pkg/cleveref)

## Rust architecture

1. **Project loader.** Start at the root document, discover reachable `.tex` and `.bib` files, and preserve file paths and source spans for diagnostics. Cache parsed files and preserve occurrences of repeated includes for text counting. Flag include cycles and unresolved inputs.
2. **Parser and document model.** Use a tolerant parser that preserves comments, nesting, and source ranges. Build a shared index of citations, bibliography entries, labels, reference occurrences, figures, and prose spans. Track which inputs are incomplete so rules can distinguish a missing item from an item the analyzer could not resolve.
3. **Rule registry.** Implement rules against a shared Rust `Rule` interface. Each rule declares a stable ID, default severity, required inputs, and an `evaluate` method that returns diagnostics. Adding a check reuses the shared document model and requires a rule implementation, registration, catalog entry, and fixture. The CLI and output formats use the same registry.
4. **CLI and reporters.** Produce human-readable messages and JSON with the same rule IDs, severities, source locations, and suggested actions. Keep ordering deterministic for CI and test comparisons. Support a severity threshold for CI and `thesis-lint explain TL302` for access to the rule catalog. Report whether an enabled check passed, found a violation, or could not be evaluated. CI can require a complete evaluation.

An author would run `thesis-lint check main.tex --config thesis-lint.toml --pdf build/main.pdf`. A terminal finding could read `chapters/method.tex:42:3 [TL302] Figure 'fig:pipeline' has no reference in the thesis body. Add a reference where you discuss the figure.`

Start by evaluating the Rust parser from Badness on representative thesis templates. Verify source spans, recovery from incomplete input, nested commands, citation arguments, and separation of prose from comments, math, and verbatim text. Tree-sitter LaTeX is an alternative if its grammar and Rust bindings fit those extraction needs better. Keep parser-specific types behind the document model so rules can be tested with either approach. [Badness architecture](https://badness.dev/development/architecture) · [Tree-sitter LaTeX grammar and limitations](https://github.com/latex-lsp/tree-sitter-latex)

## Interpretation and incomplete input

- **Words and characters.** Use a documented text scope. A starting policy includes running body prose and the text inside recognized formatting commands. It excludes markup, comments, math, code, bibliography entries, headings, and captions. Template-specific macros, front matter, and appendices require explicit mapping or scope selection. Use Unicode word boundaries and grapheme clusters so that a decomposed accented character counts as one visible character. [Unicode Text Segmentation](https://www.unicode.org/reports/tr29/) · [TeXcount manual](https://tug.ctan.org/support/texcount/doc/TeXcount.pdf)
- **Pages.** The PDF supplies the physical page count. A printed page number may restart or use Roman numerals, so body ranges refer to positions in the PDF. When an enabled page check lacks a readable PDF, report that it could not be evaluated. Build provenance matters because an older PDF measures an earlier revision. [lopdf page API](https://docs.rs/lopdf/latest/lopdf/struct.Document.html#method.get_pages)
- **Cross-file findings.** A missing chapter may contain the only reference to a figure, and an unreadable bibliography may contain a seemingly unknown key. Report the unresolved input and mark dependent checks as unevaluated when it could change the result. Treat manually maintained `thebibliography` environments as unsupported bibliography inputs in the initial release. Computed file names, arbitrary macro expansion, and commands from unknown packages limit what source analysis can infer. A prose mention such as “Figure 2” can be recorded as a future heuristic because it could refer to an external figure.

## Implementation and evaluation

1. Test parser candidates on a small set of thesis templates and establish the supported constructs and measurement policy.
2. Build the project loader, rule registry, and CLI. Use one figure in an included chapter and a reference in another chapter as the first end-to-end test. Add bibliography resolution and citation policy checks using the same model.
3. Add word, character, and PDF page rules. Deliver the rule catalog with runnable positive and negative examples and a sample profile with illustrative thresholds.
4. Evaluate the linter on controlled fixtures and manually annotated, publicly available thesis projects. Report precision and recall per diagnostic rule and how often checks could not be evaluated. Compare overlapping diagnostics with Badness and compare word counts with TeXcount under equivalent counting scopes. Check character counts against hand-counted Unicode fixtures and page counts against PDFs with known physical page totals and range boundaries.

The release should demonstrate that a citation resolves to an entry in a `.bib` file and a figure reference resolves across chapters. Repeated citations and `\nocite{*}` should leave the distinct cited-source count unchanged. Policy changes should take effect through configuration, and missing inputs should produce an unevaluated result for dependent checks. To demonstrate extensibility, add a rule requiring tables to be referenced in the body using the existing label and reference index. The CLI and reporters should pick up that rule through the registry.

## Development workflow

On x86_64 Linux, run `nix develop` from the repository root to enter the Rust development shell defined in `flake.nix`. It supplies Cargo, rustc, rustfmt, and Clippy. The repository currently has no Cargo manifest. To start the planned CLI, run `cargo init --bin --name thesis-lint .` once in the root. Subsequent development uses that crate.

Use a small thesis fixture to drive each rule change. For example, to develop `TL302`, put a labeled figure in one chapter and a reference to it in a second chapter. Have an integration test run the CLI on the root document and assert that the figure has no finding. Then exercise two variations:

- Remove the reference while keeping both chapters readable. Expect a `TL302` finding at the figure in the first chapter.
- Make the chapter containing the reference unavailable. Expect an unresolved-input diagnostic and an unevaluated figure check.

Run the focused test while editing with `cargo test tl302` if the test names contain `tl302`. Once the check command exists, inspect the same fixture manually with `cargo run -- check path/to/main.tex`, substituting the fixture's root file. Verify that the reported path and location lead the author to the figure. Keep the fixture, rule registration, and catalog examples together when submitting the change.

Before review, run the following from the crate root. These commands can also serve as the initial CI checks once the crate exists.

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
