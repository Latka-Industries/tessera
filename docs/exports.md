# Export views — contracts

**Status:** specification for decoded **views** of a `.tes` file. Canonical storage is [layout_v0.md](layout_v0.md); exports are **projections**, not round-trip source.

Related: [layout_v0.md](layout_v0.md) (wire format), [engine.md](engine.md) (module map), [cli.md](cli.md), [decisions](decisions.md), [roadmap](roadmap.md).

---

## Principles

1. **Models read views, not wire format** — pipelines request Markdown,
   semantic HTML, plain AI text, JSONL, or typed multimodal parts. `.tes` does
   not claim to fix model memory; it claims structured chunks so pipelines are
   not stuck on lossy PDF/DOCX→Markdown conversion.
2. **Markup is profile-specific** — `--ai-text` remains markup-free;
   Markdown is the compact default for general LLM prompts (models know it
   well); AI HTML is a sanitized semantic fragment. Do not treat “Markdown
   syntax in embeddings” as a Tessera advantage without measurements in
   [benchmarks.md](benchmarks.md).
3. **HTML is an export** — generated from chunks + theme; see [format-comparison.md](format-comparison.md).
4. **Lossy is explicit** — Markdown/HTML/PDF exports document what they drop.

---

## View catalog

| View | CLI flag | Primary consumer |
| --- | --- | --- |
| Raw text | `--raw` | Editors, diff, “show me bytes” |
| Linear text | `--linear` | Reading order, TTS, simple ingest |
| AI text | `--ai-text` | LLM context windows |
| Chunks JSONL | `--chunks-jsonl` | RAG indexing |
| Markdown | `--markdown` | Git, Obsidian migration, pandoc |
| HTML | `--html` | Browser preview, static site |
| AI Markdown/HTML | `--ai --format markdown\|html` | LLM prompts |
| Metadata | `--meta json\|yaml\|toml` | Agents, static-site tools |
| Bibliography | `--bibliography` | Research mode |
| Attachment bytes | `--attachment` | Explicit download of inert attachment chunk |
| PDF | `--pdf` | Print / send (themed) |

v0 implementation target: **`--raw`**, **`--linear`**, **`--ai-text`**, **`--chunks-jsonl`**,
plus Markdown/HTML/PDF/bibliography/attachment as shipped.

---

## `--raw`

**One chunk or whole file UTF-8** without structural decoration.

| Flag | Behavior |
| --- | --- |
| _(default)_ | Concatenate all text chunk **bodies** in reading order, `\n\n` between chunks |
| `--chunk ID` | Single text chunk body only |
| `--chapter N` | Text bodies in the Nth H1-bounded chapter only (1-based) |
| `--include-headers` | Prefix each chunk with `[chunk_id=N role=heading level=2]\n` (debug) |

**Guarantees:**

- Output is valid UTF-8 (invalid surrogate pairs rejected at write time).
- No HTML, Markdown, or LaTeX syntax unless literally present in authored body.

---

## `--linear`

Reading-order prose with **light structure markers** for human scan (not for models).

**Format:** plain text with optional prefix lines:

```text
# Methods

We measured temperature at 15 stations.

## Results

The mean was 12.4°C.
```

| Source | Rule |
| --- | --- |
| `role: heading` | Prefix `#` repeated `level` times + space + body |
| `role: paragraph` | Body only |
| `role: list_item` | `- ` or sequential `1.` / `2.` / … from `list_kind` (contiguous ordered runs; nested depths restart) |
| `role: table` | v0 TSV; v1 structured cells in reading order |
| `attachment` | `[attachment filename=… media_type=… sha256=…]` (+ optional caption line); never embeds bytes |
| `layout` | Lossy: place content (+ leading spaces as rough skip); `---` for rules; vspace → blank line (D24) |
| Links | Inline `[display](doc:UUID/chunk)` form |

**Guarantees:**

- Deterministic given same `.tes` bytes.
- De-hyphenated soft breaks: **not applied in v0** (import normalizes).

---

## `--ai-text`

Optimized for **LLM context** — no markup, minimal noise.

**Rules:**

| Include | Exclude |
| --- | --- |
| Text chunk bodies in reading order | Heading `#` markers (structure via separate JSONL fields if needed) |
| Resolved cite quotes as plain sentences | `\cite{}`, `\footnote{}` / `\endnote{}` |
| Layout place content (+ rough leading spaces); `---` for rules | Same lossy layout projection as Markdown (D24) |
| Table cell text row-by-row | HTML/MD syntax |
| Single `\n\n` between chunks | Chunk ids in prose (unless `--annotate`) |

**Cite handling:**

```text
Smith (2024) reported that we measured temperature at 15 stations.
```

Resolved from cite chunks + link table; unresolved cites → `[citation unresolved: label]`.

| Flag | Behavior |
| --- | --- |
| `--annotate` | Prefix each chunk with `<!-- chunk:12 -->` (machine-oriented) |
| `--no-cites` | Omit cite chunk expansion |

**Guarantee:** Output MUST NOT contain HTML tags or Markdown sigils introduced by the exporter.

---

## `--ai --format markdown|html` (layout v1 profile)

General LLM prompting defaults to Markdown because headings, lists, emphasis,
links, citations, math, and image positions are compact and familiar to
models. Semantic HTML is available when explicit element boundaries matter.

| Format | Contract |
| --- | --- |
| `markdown` | Reconstruct structure and ranged spans; no presentation wrappers |
| `html` | Semantic fragment only; no CSS, scripts, navigation, or theme wrappers |

Both are projections of the same typed blocks/spans. Neither is canonical.
`--ai-text` remains the choice for pure-text embeddings.

Images in either textual view include an anchor, alt text, and caption.
Pixels are delivered by a library-level typed multimodal export
(`Text | Image | Text`), not as base64 inside prose.

---

## `--chunks-jsonl`

One JSON object per line — **one row per index entry** with `chunk_flags & 1` by default.

**Schema (v0):**

```json
{
  "doc_id": "550e8400-e29b-41d4-a716-446655440000",
  "doc_title": "Meeting notes",
  "chunk_id": 3,
  "chunk_type": "text",
  "role": "paragraph",
  "level": null,
  "byte_len": 142,
  "text": "We agreed to ship v0 in June."
}
```

| Field | Notes |
| --- | --- |
| `doc_id`, `doc_title` | From catalog |
| `chunk_id`, `chunk_type` | From index |
| `role`, `level`, `list_kind` | From text header JSON |
| `spans` | Layout v1 ranged inline semantics |
| `text` | Body UTF-8 only |

**Cite rows** (`chunk_type: cite`):

```json
{
  "chunk_id": 8,
  "chunk_type": "cite",
  "quote": "We measured …",
  "target_doc_id": "...",
  "target_chunk_id": 12,
  "target_byte_start": 0,
  "target_byte_end": 42,
  "resolved_text": "We measured temperature …"
}
```

Optional `target_byte_start` / `target_byte_end` are half-open UTF-8 offsets on
the target chunk body when the cite has a ranged span.

| Flag | Behavior |
| --- | --- |
| `--all-types` | Include image/slide stubs with `"text": null` |
| `--max-bytes N` | Split long text bodies (future; see [decisions](decisions.md#rag-chunking-policy)) |

**Guarantee:** Each line is valid JSON; file is UTF-8.

---

## `--markdown`

**Lossy** export for git and human editing.

| Tessera | Markdown |
| --- | --- |
| `heading` | ATX `#` |
| `list_item` | `-` or `1.` |
| `code_block` | Fenced code with optional language |
| `blockquote` | `>` |
| `table` | v0 TSV fallback; v1 structured GFM-compatible table |
| Internal link | `[title](<doc_id>.tes#chunk-12)` (vault-relative convention) |
| Cite | Pandoc-style `[@label]` plus a generated `## References` list (numeric) |

**Non-goals v0:** lossless round-trip from exported Markdown back to identical
chunks. Layout v1 adds a lossless editor profile, **Tessera Markdown**
(working nickname Tessprek), with attributes/directives for ids, spans,
placement, citations, and other enum-backed fields.

---

## `--html`

Semantic HTML5 projection of reading-order content. List-item chunks with the
same `list_kind` / `list_depth` are coalesced into a single `<ul>` / `<ol>`
(so ordered lists number `1. 2. 3.` instead of restarting). Display and inline
math render to **MathML** via KaTeX at export time (LaTeX remains the stored
source; fallback is escaped TeX in `<code class="math-fallback">`).

Generated **DOM-like** HTML5 fragment + linked theme CSS.

```html
<article data-doc-id="550e8400-e29b-41d4-a716-446655440000">
  <h2 id="chunk-2">Methods</h2>
  <p data-chunk-id="3">We measured …</p>
</article>
```

| Flag | Behavior |
| --- | --- |
| `--theme PATH` | Inject `<link rel="stylesheet">` |
| `--standalone` | Full `<!DOCTYPE html>` wrapper |
| `--embed-css` | Inline theme for single-file share |

**Mapping:** chunk `role` → element name; `class` from header JSON → `class`
attribute. Presentation from theme only for prose — **no exporter-owned look**
beyond structural hooks. **Layout chunks (D24)** emit `.tes-layout` /
`.tes-layout-place` / `.tes-layout-vspace` / `.tes-layout-rule` with measure
hints as data attrs + minimal positioning styles (theme CSS owns chrome).

**Cite markers:** `\quote` / ranged cite blocks emit
`<p data-chunk-id="…" class="citation" [data-target-doc] [data-target-chunk] [data-byte-start] [data-byte-end]>`;
biblio stubs and inline `\cite{key}` use numeric / `[@key]` markers plus the
bibliography section. Native PDF still skips cite chunks (see [print_ir.md](print_ir.md)).

**Notes:** `\footnote` / `\endnote` emit
`<sup class="footnote|endnote" title="…">` (body in `title`; no extra note
chunks). Native PDF places footnotes in the page band and endnotes after body
([print_ir.md](print_ir.md)).

**Phase:** implemented in Phase 6.

Website/preview HTML and AI HTML are distinct profiles. The former may link a
trusted external theme and standalone scaffolding; the latter is always a
sanitized fragment.

---

## `--bibliography`

Export **BibTeX** or **CSL JSON** from cite-chunk `source` metadata (fallback:
`label` / `quote` / `page`). Import via `tes import --bibtex` / `--csl-json`.

In-text rendering uses catalog/template `cite_style_id` (v0 ships `numeric`:
`[1]`, `[2]`, …). Display style is never stored inside cite payloads.

---

## `--attachment`

Write the **opaque bytes** of one attachment chunk. This is an explicit
download path — text/HTML/AI views only list metadata and never embed or
execute attachment payloads.

| Flag | Behavior |
| --- | --- |
| `--chunk ID` | **Required** attachment chunk id |
| `-o PATH` | **Required** output path for raw bytes |

`tes serve` exposes the same bytes at `/attachment/{id}` with
`Content-Disposition: attachment` and `X-Content-Type-Options: nosniff`.

---

## `--pdf`

Paginated PDF (**0.2.0**). **Direction (D21):** native layout via the
[print IR](print_ir.md) and **`ariadnes-weave`** (profiles such as `print` /
`manuscript` / `deck`). Native PDF (the CLI default since 0.3.0 / THI-350)
requires Cargo feature `native-pdf` (crate default). `--backend chromium`
remains the HTML + print-theme CSS → headless Chromium/Chrome path
(`TES_CHROME` or auto-detect). On Linux and in CI, Tessera passes `--no-sandbox`
when needed (`TES_CHROME_NO_SANDBOX`).

Optional weave font packs: Cargo features `weave-cjk`, `weave-emoji`,
`weave-icons` (pass-through to `ariadnes-weave`). Native CLI emit uses sealed
faces only; library embeds can pin host TTFs via weave `EmitOptions` /
`TextRun::face` ([print IR](print_ir.md#host-pinned-faces-ariadnes-weave--022)).
Pack `weave.toml` (manifest `weave` or convention) sparsely overlays
`LayoutKnobs` for native PDF (D23). Optional `weave.css` (manifest `weave_css`,
or `weave.css` when that file exists) is the weave CSS subset, applied after
those knobs. Theme CSS, including `themes/print.css`, stays Chromium-only.
Pack `fonts.toml` (id → relative `.ttf`/`.otf`) loads into
`EmitOptions::pinned_faces` for sealed `\font{id}{…}` spans (D23 / THI-356).
Category defaults (`[text|heading|quote|cite].font` = pin id) apply when a run
has no `TextRun.face`; explicit `\font` still overrides (THI-360).
Native PDF with weave **0.2.15+** paints per-chunk `align`, `{heading}`
chrome, and `\footnote` / `\endnote` (THI-398 / 409 / 396), keeps headings /
`\box` / display math / tables **in** `\columns` (THI-416; figures still span),
and honors optional heading `body_size` for per-section body type (THI-435).
**0.3.8** also stores heading `leading_milli`, `space_before_pt`, and
`space_after_pt` (THI-810). **0.3.9** raises that leading cap to 100
(`800..=100000` on a `u32`; THI-813). **0.3.10** allows those three spacing
fields on `paragraph`, `blockquote`, `list_item`, and `callout` (THI-815) and
pins weave **0.2.21** to paint both section and per-block spacing in native PDF;
HTML export ignores them.
Weave **0.2.19** / Tessera **0.3.6** paints per-figure `title_align`,
`caption_align`, `scale_milli`, and `crop` from the figure chunk (THI-778 /
THI-785). The embedded PNG or JPEG stays whole. A library `PdfColorOverlay`
(background, text, accent) can recolor that native output after the pack
without writing the pack (THI-771 / **0.3.5** / weave **0.2.18**).

| Flag | Behavior |
| --- | --- |
| `-o PATH` | **Required** output PDF path |
| `--backend chromium\|native` | `native` (default; ariadnes-weave; needs `native-pdf`) or `chromium` |
| `--theme-id ID` | Pack theme for Chromium HTML-print; also selects native profile when set (`print` / `manuscript` / `deck`) |
| `--template ID` / `--template-root DIR` | Template pack (Chromium CSS; native optional `weave.toml` / `weave.css`) |
| `--chapter N` | Restrict body to the Nth H1-bounded chapter (1-based; same flag on all export views) |

PDF is a lossy print sink — never an editable canonical source. Browser
preview (`tes serve`) stays on semantic HTML + CSS. Native PDF and HTML preview
share **structure** (`.tes` chunks), not a single CSS pagination engine.
Manuscript / beta-reader **print profile** `manuscript` encodes Courier-like /
double-spaced policy in `ariadnes-weave`; the pack theme `manuscript` remains
for HTML/Chromium.

---

## `--meta json|yaml|toml` (layout v1 profile)

Export catalog-only metadata for agents and static-site generators. The reverse
operation, `tes meta set PATH --from meta.toml` (and YAML/JSON equivalents),
validates and updates the catalog without replacing body chunks.

---

## Import symmetry

| Import command | Builds |
| --- | --- |
| `tes import --markdown` | text chunks + optional link table |
| `tes import --html` | semantic blocks per [decisions](decisions.md#html-import) |
| `tes import --pdf` | text + optional page chunks (**Future** — not shipped) |

Import **parses once**; subsequent exports read chunks — re-exported Markdown/HTML will not match source byte-for-byte.

---

## Testing exports

Acceptance tests (fixture-driven):

1. `note_one_chunk.tes` → `--raw` equals golden `.txt`
2. Same → `--ai-text` equals golden (no tags)
3. `--chunks-jsonl` line count = reading-order text chunk count
4. `--markdown` round-trip **structure** preserved (not bytes)

Fixtures: [layout_v0 — golden fixtures](layout_v0.md#golden-fixtures-planned).
