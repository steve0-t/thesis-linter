# Desktop integration for `thesis-lint`

The desktop app lets a thesis author open the main LaTeX file, apply an optional policy, run the existing linter, and jump from a finding to the relevant source. Analysis runs locally against saved files. The app can also check the physical page count of a compiled PDF supplied by the author.

Use **Tauri 2 with Svelte, TypeScript, and Vite** for the first implementation. A client-rendered **Leptos** frontend is also viable and can use the same Rust backend and command contract. Start with an x86_64 Linux build because the repository already has a Nix development shell for that target. [Tauri project templates](https://v2.tauri.app/start/create-project/) · [Vite setup](https://v2.tauri.app/start/frontend/vite/) · [Leptos setup](https://v2.tauri.app/start/frontend/leptos/) · [Repository development shell](flake.nix#L20)

## What the desktop app reuses

The current CLI validates a TOML policy, loads the root `.tex` file and its reachable LaTeX and BibTeX files, and evaluates the registered rules. The registry covers bibliography and citation checks, word and character estimates, physical PDF pages, and figure and table checks. It embeds the Markdown rule explanations. The desktop app can reuse this pipeline and its report format. [CLI entry point](src/main.rs#L36) · [Document loader](src/loader.rs#L88) · [Rule registry](src/rules.rs#L296)

The proposed layout keeps the existing crate at the repository root and adds the desktop app under `desktop/`. The root package exposes a library through `src/lib.rs` and continues to build the CLI through `src/main.rs`. The native Tauri crate in `desktop/src-tauri/` depends on the root crate by path. The frontend lives under `desktop/` and communicates with the native backend through Tauri commands. This layout lets the CLI build without desktop system dependencies.

## Milestone 1 — Extract a shared Rust library

1. Use the existing CLI tests as a baseline. Run `cargo test` in the existing development shell and capture the example thesis report with the command below. Keep the same input paths when comparing reports because paths are part of the JSON.
2. Add `src/lib.rs` and move the check pipeline into a function such as `check(CheckRequest) -> Result<Report, CheckError>`. Give `CheckRequest` the root document path and optional policy and PDF paths. Reuse the current policy parser, document loader, and rule registry.
3. Expose the existing report fields and a rule lookup that returns the rule ID, Markdown explanation, and required inputs. Keep policy and root-path validation in the shared function so both entry points handle invalid inputs consistently.
4. Make `src/main.rs` call the library. Preserve text and JSON output, `explain`, `--fail-on`, `--require-complete`, and exit codes. Keep the existing distinction between a failure to start a check and a completed report containing findings or incomplete rules.

```sh
cargo run -- check examples/thesis/main.tex --config examples/thesis/profile.toml --format json
```

**Acceptance criteria** — The existing CLI suite passes. The example report has the same fields, rule results, and finding locations before and after extraction. `explain TL302` still includes the catalog text and required inputs. [CLI integration tests](tests/cli.rs) · [Example thesis](examples/thesis/main.tex) · [Example policy](examples/thesis/profile.toml)

## Milestone 2 — Create the Tauri app and connect one check

1. Scaffold a Tauri app under `desktop/` using the Svelte and TypeScript template. Connect its Vite dev server and production asset directory to Tauri. Extend the Nix development shell with Node.js and the Linux desktop build dependencies, including WebKitGTK, for the selected target. [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) · [Tauri Vite configuration](https://v2.tauri.app/start/frontend/vite/)
2. Add the root linter crate as a path dependency of `desktop/src-tauri/`. Register an async `run_lint` command and execute the synchronous check on a blocking worker. Pass the serialized report back to the frontend and return actionable errors for invalid policy or root inputs. [Calling Rust from the frontend](https://v2.tauri.app/develop/calling-rust/)
3. Add native file pickers for the required root `.tex` file and optional TOML policy and PDF. Label the omitted policy as the default policy. Keep the selected paths visible, retain them when a picker is canceled, and enable **Run check** once a root file is selected. [Tauri dialog plugin](https://v2.tauri.app/plugin/dialog/)
4. Track the selected inputs and the inputs used for the current report. Allow one run at a time and show a running indicator. If the author changes an input, mark the previous report as stale and prompt them to run the check again.

**Acceptance criteria** — The app launches in development mode and the author can select the bundled thesis and policy, run a check, and see the same rule results as in the CLI. An invalid policy displays a configuration error and the author can select a corrected policy and retry.

## Milestone 3 — Present results and navigate to source

Use the current JSON report as the initial UI contract.

| Report data | Desktop behavior |
| --- | --- |
| `inputs[]` | Display input diagnostics such as a missing chapter, unreadable bibliography, or parser error. Show the reported location and suggestion. |
| `rules[]` | Display each rule’s ID, severity, and status. Show `observed` and `reason` when present. |
| `status` and `complete` | Show `passed`, `violation`, and `unevaluated` distinctly. A violation with `complete: false` still shows its findings and is labeled partial. |
| `findings[]` | Show each finding’s file, line, column, message, and suggestion. |
| Absent rule rows | The report can omit rules disabled by policy or missing configuration, such as the page check when `min_pages` is unset. Calculate the summary from returned rows. |

1. Build a results pane with counts for violations, passed rules, and unevaluated rules. Allow filtering by status and severity. Keep input diagnostics visible even when a rule filter is active. [Report assembly](src/main.rs#L75) · [Rule result model](src/rules.rs#L13)
2. Add an `explain_rule` command backed by the shared registry. Display the explanation and LaTeX examples when the author selects a rule. Handle an unknown rule ID as a lookup error. [Rule registry](src/rules.rs#L296)
3. Add a read-only source preview for findings. Request the preview using a finding from the current report and show the source around its location. Convert the linter’s one-based Unicode scalar column to the indexing used by the preview. If the file becomes unavailable, keep the original finding visible and show the preview error. [Finding model](src/model.rs#L36) · [Source locations](src/loader.rs#L22)

**Acceptance criteria** — A figure reference finding in an included chapter opens that chapter at the reported location and shows its rule explanation. With a missing chapter, the app shows the input diagnostic and the affected unevaluated rules. Partial violations retain their findings after filtering.

## Milestone 4 — Apply the desktop file-access scope

1. Use the selected root document’s parent as the initial project directory. Record the selected paths and approved directories in the native backend. Allow the author to select a wider directory if the thesis legitimately keeps chapters or bibliography files outside the initial project directory.
2. Add a way for the desktop caller to supply a read scope to the shared loader. Check resolved paths before reading source and bibliography files. Canonicalize existing targets for the scope check so a symlink cannot silently redirect a read outside an approved directory. Preserve the current include resolution order for allowed files and the existing CLI behavior. [Source resolution and bibliography loading](src/loader.rs#L142)
3. Return blocked includes and bibliographies through the existing input diagnostics and mark affected rules incomplete as appropriate. Apply the same read scope to source previews. Permit reading the separately selected policy and PDF for their specific purposes.

**Acceptance criteria** — A thesis reads its included chapters and bibliography inside the approved directory. An external include, including one reached through a symlink, produces a diagnostic until its directory is explicitly approved. Once approved, rerunning the check evaluates the affected rules using that file.

## Milestone 5 — Verify PDF support and package the app

1. Accept a separately compiled, current PDF. Use the existing `TL203` rule and retain its policy semantics. `min_pages` enables the check. An optional `page_range` selects an inclusive, one-based range of physical PDF pages. The author supplies a PDF that matches the source revision. [PDF rule](src/rules.rs#L193) · [Page-count catalog entry](catalog/TL203.md)
2. For the first Linux package, use the installed Poppler `pdfinfo` and document how to install it for the chosen distribution. The Nix shell already includes Poppler for development. If a later package ships `pdfinfo` itself, resolve the bundled executable explicitly in the native backend. [Nix development shell](flake.nix#L30) · [Tauri sidecars](https://v2.tauri.app/develop/sidecar/)
3. Use the two-page test fixture to check passing and failing thresholds. Verify missing PDFs, unreadable PDFs, ranges beyond the document length, and missing `pdfinfo`. In these cases an enabled page check should show **Unevaluated** with its reason while the source checks still return results. [Two-page fixture](tests/two-pages.pdf) · [Physical range tests](tests/cli.rs#L149)
4. Build the package with `npm run tauri build` from `desktop/` and test it on the target Linux environment without the Nix development shell active. Verify that the app launches, opens the native pickers, and analyzes the example without a dev server. Test PDF support with and without the installed helper and document the observed behavior. [Tauri distribution guide](https://v2.tauri.app/distribute/)

**Acceptance criteria** — The installed app can complete the example workflow and display findings with source locations. With Poppler installed, the two-page fixture reports the expected count. Without Poppler, the source checks still run and the enabled page check explains why it could not be evaluated.

## If Leptos is selected

Replace the Svelte and Vite setup in milestone 2 with the Tauri Leptos template. Use client rendering, the WASM target, and Trunk for development and production builds. Use a `wasm-bindgen` bridge for Tauri `invoke` and deserialize command responses into Rust UI types. The shared library, command names, report behavior, and acceptance criteria stay the same. Build the Linux package with `cargo tauri build` from the app directory. [Tauri Leptos configuration](https://v2.tauri.app/start/frontend/leptos/) · [Tauri distribution guide](https://v2.tauri.app/distribute/)
