# thesis-lint

Check citations, length requirements, and references to figures and tables across a LaTeX thesis. A profile supplies institutional thresholds. Without a profile the CLI checks unknown citation keys, figure labels, and figure and table references.

## Run

Enter the development shell with `nix develop` on x86_64 Linux. Outside Nix, install Rust and Poppler's `pdfinfo` for PDF checks and the page-count integration test.

```sh
cargo run -- check examples/thesis/main.tex --config examples/thesis/profile.toml
cargo run -- explain TL302
cargo run -- check main.tex --config thesis-lint.toml --pdf build/main.pdf --format json --fail-on error --require-complete
```

The first example finds one distinct cited source, including a repeated citation, and resolves the figure and table from a different chapter. The [rule catalog](catalog/) includes problematic and corrected body fragments. Use the citation examples with bibliography entries named `a` and `b`. For TL203, place each body in a document, compile it, and pass its PDF.

## Policy and output

The [sample TOML profile](examples/thesis/profile.toml) illustrates the syntax. Thresholds and the allowed-command check activate only when configured.

| Setting | Meaning |
| --- | --- |
| `min_sources`, `min_words`, `min_characters`, `min_pages` | Inclusive minimum counts |
| `page_range = [2, 5]` | Measure physical PDF pages 2 through 5 inclusive. Supply the PDF for the revision under review. |
| `count_whitespace` | Include one space per internal run of whitespace. Defaults to false. |
| `include_headings`, `include_captions` | Include that text in length estimates. Both default to false. |
| `main_matter_only` | Start body measurement at `\mainmatter` and stop at `\appendix` or `\backmatter`. Use this with documents that mark the start of main matter. |
| `allowed_citations` | Array of permitted citation command names without backslashes |
| `[aliases]` | Map a template command name to a supported command with the same arguments. For example, `subfileinclude = "include"` or `mycite = "parencite"`. Use `mycite` in the allowlist to allow that spelling. |
| `[severity]` | Set a rule ID to `off`, `info`, `warning`, or `error`. The default is `warning`. |

Each enabled rule has a status, severity and ordered findings. Locations use one-based lines and Unicode-scalar columns. JSON source ranges are half-open UTF-8 byte offsets. JSON also carries input issues, measured counts and a `complete` flag. A confirmed violation can coexist with missing evidence for other occurrences. For an incomplete source, an observed count is a partial measurement. A lower bound that already meets a minimum can establish a pass.

Exit code 0 means the selected CI policy succeeded. Code 1 means a violation reached `--fail-on` (default `warning`) or an enabled check was incomplete under `--require-complete`. Use `--fail-on off` to report findings without failing on severity. Code 2 indicates a usage, root-path or profile error.

## Source scope

The loader uses the Badness LaTeX and BibTeX parsers. Literal paths resolve from the root document directory, then the including file's directory. Missing extensions default to `.tex` and `.bib`. Parsed files are cached and repeated includes are measured each time. Bibliography declarations can appear in the preamble. A standalone fragment is treated as body prose.

Body estimates use Unicode words and extended grapheme clusters. Recognized inline formatting includes `emph`, `textbf`, `textit`, `texttt`, `textrm`, `textsf`, `underline` and `mbox`. Comments, math, verbatim, floats and command metadata are excluded by default. Citation and reference checks use running prose, even when caption or heading text contributes to length. References can use `ref`, `autoref`, `cref`, `Cref`, `pageref` or `eqref`. Multiple figure labels are alternatives.

The citation index recognizes single-group `cite`, `citep`, `citet`, `parencite`, `textcite`, `autocite`, `footcite`, `supercite`, `citeauthor` and `citeyear`, including optional notes and comma-separated keys. Explicit `nocite` keys are checked for resolution. They contribute zero to the source minimum.

Extraction uses source syntax. Unknown macro arguments are skipped, conditionals can expose multiple branches, and macro definitions, TeX search paths and rendered page numbering require interpretation beyond the supported subset. Literal includes should contain balanced constructs. Computed inputs and manual bibliographies produce input issues. A supplied PDF measures pagination independently of whether TeX sources are complete.

## Verification

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The [evaluation](EVALUATION.md) records the controlled examples, public-template observations and external comparisons.
