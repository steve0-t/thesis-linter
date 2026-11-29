# Initial evaluation

## Parser selection

The implementation uses `badness-parser` 0.13 for both LaTeX and BibTeX. Its concrete syntax tree retains the source ranges of control words, bracketed notes, brace groups, comments, math, inline verbatim and environment delimiters. The loader extracts the command token's position because a command node can also contain preceding comments. The integration tests exercise nested formatting, starred figures, multiple citation notes, decomposed accents, cycle detection and parser recovery. The selected parser supported these fixtures, so the implementation uses one backend. [Badness architecture](https://badness.dev/development/architecture)

## Scored sample

Each rule had a controlled passing and failing example. Eight pairs use the bodies in the rule catalog. TL203 uses a two-page PDF and inclusive ranges covering one or both pages. The additional public inputs were:

- The FOM template, rooted at `thesis_main.tex`, with the accompanying `thesis_main.pdf`. [Evaluated revision](https://github.com/andygrunwald/FOM-LaTeX-Template/tree/7fdde276b7252d850a8c296645de0dee8b2d680f)
- The standalone English chapter `40 - first real chapter.tex` from the scientific thesis template. Its single figure has a body reference on line 44 and a label on line 54. It has no citations or tables. No PDF was supplied for this chapter. [Evaluated chapter](https://github.com/latextemplates/scientific-thesis-template/blob/e85114a038a9227464f1c6eca2e54a8b513cf5f9/chapters-en/40%20-%20first%20real%20chapter.tex)

Run `thesis-lint check ROOT --config evaluation/public.toml --format json`, adding `--pdf PATH` for FOM. The profile uses small thresholds so a reviewer can establish the length decisions by inspection. Annotation units are individual offending occurrences for citation or float findings and one decision per minimum per document.

FOM has three body citations to `Balzert.2008`; the bibliography instead defines three numbered variants. The profile disallows 16 body uses of `footcite` and two of `cite`. Two figures lack labels. The appendix's `fig:Beispielbild` lacks a body reference. The example table and the declaration's unlabeled layout table also lack body references. The FOM PDF contains 24 physical pages. Calling the layout table a violation follows the literal table policy; a reviewer may choose a different scope for front or back matter.

| Rule | True positives | False positives | Missed | Precision | Recall | Unevaluated / runs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| TL101 | 2 | 0 | 0 | 1.00 | 1.00 | 0/4 |
| TL102 | 4 | 0 | 0 | 1.00 | 1.00 | 0/4 |
| TL103 | 19 | 0 | 0 | 1.00 | 1.00 | 0/4 |
| TL201 | 1 | 0 | 0 | 1.00 | 1.00 | 0/4 |
| TL202 | 1 | 0 | 0 | 1.00 | 1.00 | 0/4 |
| TL203 | 1 | 0 | 0 | 1.00 | 1.00 | 1/4 |
| TL301 | 3 | 0 | 0 | 1.00 | 1.00 | 0/4 |
| TL302 | 2 | 0 | 0 | 1.00 | 1.00 | 0/4 |
| TL303 | 3 | 0 | 0 | 1.00 | 1.00 | 0/4 |

The denominator for each rule comprises its controlled pair and the two public inputs. Unevaluated cases are counted separately from precision and recall. Most length violations in this sample are constructed. These results establish behavior on particular examples and provide little evidence about prevalence or accuracy across other thesis styles.

## Incomplete project

Running the same profile against the entire scientific template via `main-english.tex` follows its aliased `subfileinclude` commands. Two TeX distribution inputs, `ushyphex` and `glyphtounicode`, are absent from the checkout. TL102, TL301, TL302 and TL303 returned unevaluated. TL103 returned confirmed violations with incomplete coverage. TL203 was unevaluated without a PDF. The three remaining minima were already satisfied by visible evidence. This run exercises incomplete coverage and is outside the scored sample.

## Measurement checks

- TeXcount 3.1.1 reports five text words, two heading words and two caption words on `tests/fixtures/word-scope.tex`. TL201 with the default prose scope also reports five. Reproduce with `texcount tests/fixtures/word-scope.tex` and the public profile.
- The Unicode fixture repeats a fragment containing decomposed `Café` and `x`. The two occurrences contain four words, ten non-whitespace graphemes and three normalized spaces. The CLI test expects thirteen characters with whitespace enabled.
- The PDF fixture has two physical page objects. The page tests cover the entire two-page range, the last page alone, and an endpoint past the end. The incomplete-input fixture also checks a missing PDF.

## Cross-linter comparison

From `tests/fixtures/overlap`, run `badness lint --select undefined-citation --select unreferenced-label .` and `thesis-lint check main.tex`. Badness 0.13.0, Badness 0.30.0 and thesis-lint identify the missing citation key and the unused figure label. Badness accepts the second figure's caption reference as a use of its label. TL302 also reports that figure because the thesis body never discusses it.
