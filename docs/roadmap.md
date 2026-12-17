# Roadmap and phases

**Status:** M0–M11 shipped; crate **0.3.10** (native PDF default from **0.3.0** /
THI-350; Chromium is `--backend chromium`). **0.3.10** pins **`ariadnes-weave`
0.2.21**, allows `leading_milli` / `space_before_pt` / `space_after_pt` on
`paragraph`, `blockquote`, `list_item`, and `callout` (keeping `body_size`
heading-only), and forwards section and per-block spacing into Print IR
(THI-815). **0.3.9** raised the heading leading cap from 2.40 to 100
(`800..=100000` thousandths on a `u32`; THI-813). **0.3.8** stored optional
heading leading and paragraph spacing (`leading`, `space_before`, `space_after`
on `\block{}`; THI-810). **0.3.7** adds optional
`filename` / `provenance` on image payloads and Tessprek `\media{…}` (THI-791).
**0.3.6** pins weave **0.2.19** — per-figure title/caption alignment, display
scale, and crop (THI-778 / THI-785). **0.3.5** pins weave **0.2.18** and adds a
native color overlay (THI-771).
**0.3.4** pins weave **0.2.17** —
`[page.setup]` page size / side margins / footer format and align, plus pack
`weave.css` after `weave.toml`. **0.3.3** dedupes nested `\font`/`\size`
extract (THI-723). **0.3.2** pins weave **0.2.16** — mid-doc `\size{N}{…}` /
`size_milli_pt` through print + HTML (THI-714 / THI-715).
**0.3.1** added section wikilink `#` targets as heading `chunk_id` (THI-439) and
per-section `body_size` / Tessprek `\block{size=N}` (THI-435). Document-depth wire:
Tessprek v2, captions, ranged `\quote`/`\ref`, biblio `\cite` + numbering;
**D23** pack authoring complete — category fonts, master `tessera.toml`,
pack-aware LSP; native print caption/underline bridge via **`ariadnes-weave` ≥
0.2.8** / THI-349; resume dogfood wire via weave **0.2.9** / THI-324 — `\row`,
`\icon`, `\block{indent=N}`, multi-arg `\phrase`, `--theme-id resume`; long-doc
print via weave **0.2.10** / THI-390..395 — `\toc` / `\lof` / `\lot`, `\columns`,
page chrome + hyphen knobs, PDF outline; **0.2.12** pins weave **0.2.14** —
per-chunk `align`, `{heading}` chrome, `\footnote` / `\endnote`, and in-column
headings / `\box` / math / tables. M10 history tools
(`save`/`log`/`diff`/`changelog`/`export-revs`/`checkout`/`textconv`/`blame`/
`pending`/`merge-file`), layout-v1 **text wire** (spans/math/tables/lang),
**inert attachments**, and **typed TLNK targets** (external URI heap v1) are
additive wire on `layout_version = 0`. Vault TOC / multi-root membership,
catalog feature flags, GitHub Tessprek PR + push-branch summaries (THI-212 /
THI-219), manuscript conventions + `--chapter` + `manuscript` theme (THI-220),
theme polish (THI-221), `tes repair` (THI-225), and `TesOp::SetTags` are in.
**0.1.12** added parser hygiene (THI-296..299). **0.2.0** wires print IR →
**`ariadnes-weave`** (`tes export --pdf --backend native`; Chromium was still
default until **0.3.0** / THI-350) — THI-290 / THI-294 under epic THI-256. **0.2.1** requires weave
0.2.2 (`TextRun.face` / pinned faces). **0.2.5** lands D23 Tessera Phase B:
pack `weave.toml` → `EmitOptions` (THI-357), typography + aliases (THI-354),
`\phrase` (THI-355), `\font` + `fonts.toml` pins (THI-356). **0.2.6** adds
category default fonts via `weave.toml` (THI-360; weave **0.2.6**). **0.2.7**
closes D23 (THI-351): master `tessera.toml` (THI-367), pack-aware LSP
completions (THI-369), and Tessprek save/format id stability. **D24** layout
blocks (`\layout` / `place`/`vspace`/`rule`) land with THI-361..365; Tesscriptor
op-list UI is later (THI-366). **0.2.8** pins weave **0.2.8** and bridges
figure title/caption + inline underline (THI-349). **0.2.9** pins weave
**0.2.9** and lands THI-324 resume print/Tessprek surface (`\row` / `\icon` /
indent / multi-arg phrases). **0.2.10** pins weave **0.2.10** and lands the
THI-316 long-doc print slice (`\toc` / `\lof` / `\lot` / `\columns`, chrome,
hyphen, outline). **0.2.11** landed per-chunk align
(THI-398), live `{heading}` chrome (THI-409), and footnotes/endnotes (THI-396).
**0.2.12** pins weave **0.2.14** so native `\columns` keep headings / `\box` /
math / tables (THI-416), and ships `\box` plus article dogfood (THI-397;
`article_bands.tes` vs a local gitignored golden; gap notes in
`docs/thi-397-jimis-gaps.md`). **0.3.0** promotes `--backend native` to the
`tes export --pdf` default (THI-350); Chromium stays `--backend chromium`.
**0.3.1** pins weave **0.2.15** and ships section `#` wikilinks (THI-439) plus
per-section `body_size` (THI-435). **0.3.2** pins weave **0.2.16** and ships
`\size` / `size_milli_pt` wire + emit (THI-714 / THI-715). Corpus LaTeX is not
vendored. This is an implementation plan, not a release schedule.

Linear is the canonical tracker. Each phase lists acceptance criteria and doc
links.

## Capability snapshot

| Area | Shipped now | Frozen next | Later |
| --- | --- | --- | --- |
| Binary foundation | superblock, catalog, `TIDX`, `TLNK`, writer, mmap / buffered reader, verify (+ fuzz), feature flags | — | conformance kit grows continuously |
| Prose | typed text roles, Markdown/HTML import/export, Tessprek edit, ranged spans, math, code/block lang, align | — | further editor adapters |
| Tables | structured header table + TSV fallback | — | rich import/export |
| Links | internal UUID/chunk graph + typed external/attachment targets (TLNK v0/v1); light `vault.tes` (`tes vault`); multi-root membership (THI-217) | — | — |
| Media | image payload + `FigureRef`; inert attachments | — | — |
| Human render | template packs, `tes serve`, native PDF via **`ariadnes-weave`** (CLI default), Chromium PDF (`--backend chromium`), slides, theme polish; print IR; D23 pack overlays (`weave.toml` / `\font` pins / category fonts); D24 layout blocks (`\layout`) | last-page columns (THI-417); tables/math/decks; OS fonts (THI-311) | Tesscriptor layout op UI (THI-366) when needed |
| AI | raw/linear/AI text/JSONL, multimodal parts, cites/BibTeX | Markdown or semantic HTML profiles (already distinct) | — |
| History | `THST` v1, drafts, structural diff/changelog, export-revs/checkout/textconv, blame, pending, merge-file; GitHub PR + push Tessprek (THI-212 / THI-219) | — | — |

Full decisions and non-goals: [structure_v1.md](structure_v1.md).

---

## Phase 0 — Spec freeze (done)

**Goal:** Decisions and wire format written down before Rust modules multiply.

| Deliverable | Doc |
| --- | --- |
| Layout v0 | [layout_v0.md](layout_v0.md) |
| Export contracts | [exports.md](exports.md) |
| CLI surface | [cli.md](cli.md) |
| Decisions | [decisions.md](decisions.md) |
| Format strategy | [format-comparison.md](format-comparison.md) |
| Engine architecture | [engine.md](engine.md) |
| CI skeleton | `.github/workflows/ci.yml` |

**Exit criteria:** Team agrees v0 scope; first issues filed with doc links.

---

## Phase 1 — Write path

**Goal:** Create valid minimal `.tes` files on disk.

| Issue theme | Acceptance |
| --- | --- |
| `layout` types | Rust structs match [superblock](layout_v0.md#superblock-v0-64-bytes) + index row |
| Session writer | Write `empty.tes`, `note_one_chunk.tes` |
| Golden fixtures | Byte-exact fixtures under `fixtures/v0/` |
| Unit tests | Round-trip superblock + index parse |

**Depends on:** Phase 0.

---

## Phase 2 — Read path

**Goal:** mmap open, catalog + index read, no export yet.

| Issue theme | Acceptance |
| --- | --- |
| Mmap reader | Open fixture files read-only |
| `tes info` | Default table + `--json` |
| `tes verify` | Fails on truncated/corrupt fixtures; exit 1 |

**Depends on:** Phase 1.

---

## Phase 3 — Core exports

**Goal:** AI-friendly views without import pipeline.

| Issue theme | Acceptance |
| --- | --- |
| `--raw`, `--linear` | Golden diff tests |
| `--ai-text` | No HTML/MD sigils in output |
| `--chunks-jsonl` | Line count = reading-order chunks |
| Library API | `tessera_doc::io::export::*` documented in rustdoc |

**Depends on:** Phase 2. Spec: [exports.md](exports.md).

---

## Phase 4 — Markdown import

**Goal:** `tes import --markdown` → `.tes`.

| Issue theme | Acceptance |
| --- | --- |
| CommonMark + GFM tables | Headings, lists, paragraphs, code, quotes, pipe tables → `TableData` |
| Link table | External `href` optional v0 |
| Import + export | Structure preserved through MD → tes → MD |

**Depends on:** Phase 1 writer, Phase 3 export. Decisions: [Markdown](decisions.md#markdown-import--export).

---

## Phase 5 — Vault graph

**Goal:** Cross-document links and hub docs.

| Issue theme | Acceptance |
| --- | --- |
| Link table write path | GUI-less: CLI or test helper |
| `tes link resolve/backlinks` | Works on fixture vault dir |
| Hub doc fixture | [hub_links.tes](layout_v0.md#golden-fixtures) |
| Optional `vault.tes` index | Search by title without opening all files |

**Depends on:** Phase 4. Decisions: [vault](decisions.md#vault-layout), [hub](decisions.md#hub-documents).

---

## Phase 6 — HTML import + export

**Goal:** Answer the “why not HTML files?” comparison with working paths.

| Issue theme | Acceptance |
| --- | --- |
| `tes import --html` | Semantic blocks per [decisions](decisions.md#html-import) |
| `tes export --html` | Theme injection; valid HTML5 fragment |
| Preview story | Document `--standalone` + `--theme` |

**Depends on:** Phase 3, Phase 5 (internal links). See [format-comparison.md](format-comparison.md).

---

## Structure-freeze checkpoint

**Goal:** write down the layout v1 semantic contract before later modes build
incompatible one-off models.

| Issue theme | Acceptance |
| --- | --- |
| Inline structure | Enum-backed ranged spans; math uses LaTeX source only |
| Rich blocks | Structured tables; code/document language fields |
| Graph/media | Typed link targets; image payload vs figure use; inert attachments |
| Templates | Pack manifest for theme, cite style, export defaults, starter Tessera Markdown |
| Safety/evolution | [Security](security.md), optional-vs-required feature policy |
| Tracker | Tessera Linear summary current; M7–M10 populated |

This is a short specification pass, not a rewrite of M0–M6 and not a code
milestone. See [structure_v1.md](structure_v1.md).

---

## Phase 7 — Preview, themes, and print/PDF

**Goal:** “Send a PDF” from structure + print theme.

| Issue theme | Acceptance |
| --- | --- |
| Template/theme pack | Manifest, ids/hashes, draft + print CSS |
| `tes serve` | Loopback live preview; file watch; CSS-only by default |
| Images | Reusable image payload + `FigureRef`; alt/title/caption/placement, plus optional scale, crop, and title/caption alignment (THI-778 / THI-785 / **0.3.6**) |
| Print theme CSS | `@page`, margins, page breaks, accessible HTML input |
| `tes export --pdf` | Print-ready output from long-form fixture |
| One render path | Browser preview and PDF use the same semantic HTML + theme |

**Depends on:** Phase 6 and the structure-freeze checkpoint. Does not depend
on citations or slides. Non-goals: PDF as editable source; pixel coordinates
in `.tes`.

---

## Phase 8 — Research mode

**Goal:** Citations across corpus.

| Issue theme | Acceptance |
| --- | --- |
| Cite chunks + link kind 2 | Writer + ranged cite spans + graph mirror |
| Cite styles | Template-selected APA/MLA/Chicago/numeric-style projection |
| AI cite expansion | Markdown/HTML/plain projections resolve cite data |
| Bibliography interchange | BibTeX and CSL JSON import/export |

`tes import --pdf` (text + optional page rasters) remains **Future** — not part
of the shipped M8 acceptance set.

**Depends on:** Phase 5 and the structure freeze. Phase 7 is optional except
for producing an academic PDF.

---

## Phase 9 — Presentations

**Goal:** Slide chunks in same container.

| Issue theme | Acceptance |
| --- | --- |
| Slide payload v1 wire | `layout_id` + named region refs |
| Deck export | HTML or PDF slide mode |
| Reuse prose/images | Import chunks from research doc into deck |

**Depends on:** Phase 6–7. Freeform coordinates are not canonical. Decision:
[slides](decisions.md#slide-model).

---

## Phase 10 — History + review

**Goal:** full logical drafts with compact shared storage, readable diffs, and
asynchronous track changes.

| Issue theme | Acceptance |
| --- | --- |
| `THST` v1 | Content-addressed payload store + revision manifests |
| Drafts | Save/checkout/export named full revisions |
| Diff | Tessera Markdown textconv; structural `tes diff` / changelog |
| Review | Authored pending ops; redline; accept/reject; comments |
| Git interop | `.gitattributes` textconv + verified `tes merge-file`; GitHub Tessprek via THI-212/THI-219 Action |

**Depends on:** chunk hashes and stable ids specified during the structure
freeze. CRDT/live cursors are not part of M10.

---

## Phase 11 — Fiction + manuscript exports (done)

**Goal:** Chapter-scoped exports, beta-reader PDF.

| Issue theme | Acceptance |
| --- | --- |
| `doc_kind = manuscript` conventions | Scene/chapter chunking (H1 chapter, H2+ scene) — [decisions](decisions.md#manuscript-conventions-doc_kind--manuscript) |
| Chapter-scoped export flags | `--chapter N` (1-based H1 slice) |
| Manuscript PDF theme | Pack theme `manuscript`, distinct from academic `print` |

**Depends on:** Phase 7. Tracker: THI-220 (Done).

---

## Future (unscheduled)

| Theme | Notes |
| --- | --- |
| DOCX import | Office interchange, not canonical |
| CRDT / live collaboration | Post-M10; async review first |
| Page tensors | Vision `[H,W,C]` export |
| Future GUI | Workspace on top of `.tes`; separate product (name TBD) |
| Native full-text index | Projected text / external sidecar first |
| Shared wire crate with Tetration | Revisit after v0 stable |
| Spec dogfood (`.tes` mirror) | Keep `docs/*.md` readable on git; optional `.tes` mirror with MD exported from it |
| `ariadnes-weave` | Native deterministic PDF from print IR — [print_ir.md](print_ir.md), THI-256 |

---

## Next Linear issue batch

1. **Shipped:** native PDF default (THI-350) in **0.3.0**; section `#` wikilinks + `body_size` (THI-439 / THI-435) in **0.3.1**; mid-doc `\size` / `size_milli_pt` (THI-714 / THI-715) in **0.3.2**; nested `\font`/`\size` extract dedupe (THI-723) in **0.3.3**; weave **0.2.17** page setup + `weave.css` in **0.3.4**; weave **0.2.18** native color overlay (THI-771) in **0.3.5**; weave **0.2.19** per-figure align, scale, and crop (THI-778 / THI-785) in **0.3.6**; `\media{filename=…}` / provenance on image payloads (THI-791) in **0.3.7**; heading `leading` / `space_before` / `space_after` (THI-810) in **0.3.8**; heading leading cap 100 (THI-813) in **0.3.9**. Last-page column leftover is THI-417 (parked). Tesscriptor embed/rename fan-out is THI-792–794 (parent THI-790).
2. **Tesscriptor later:** layout op-list UI (THI-366) when that track resumes.
3. **optional:** `layout_version` / feature-flag bump when must-understand features land.
4. **open format / bench:** MIME/magic conformance cases and claim-backed
   benches continue as hygiene — see [mime.md](mime.md), [benchmarks.md](benchmarks.md).
5. **Done in-tree:** parser hygiene 0.1.12 (THI-296..299); print bridge 0.2.0
   (THI-288..290 / THI-292 / THI-294); D23 Phase B 0.2.5 (THI-357 / 354 / 355 / 356);
   category fonts 0.2.6 (THI-360); D24 layout blocks (THI-361..365); D23 close
   0.2.7 (THI-367 / THI-369 / save stability; epic THI-351); caption/underline
   bridge 0.2.8 (THI-349 / weave 0.2.8); resume Tessprek/print 0.2.9
   (THI-324 / 386 / 387 / weave 0.2.9); long-doc print 0.2.10
   (THI-390..395 / weave 0.2.10); align / heading chrome / footnotes 0.2.11
   (THI-398 / 409 / 396); **0.2.12** weave **0.2.14** pin + `\box` + article
   dogfood (THI-416 / 412 / 414 / 397); **0.3.0** native PDF default (THI-350);
   **0.3.1** weave **0.2.15** + section wikilinks / `body_size` (THI-439 / 435);
   **0.3.2** weave **0.2.16** + `\size` / `size_milli_pt` (THI-714 / 715);
   **0.3.3** nested `\font`/`\size` extract dedupe (THI-723);
   **0.3.4** weave **0.2.17** page setup + pack `weave.css`;
   **0.3.5** weave **0.2.18** native color overlay (THI-771);
   **0.3.6** weave **0.2.19** per-figure align, scale, and crop (THI-778 / 785);
   **0.3.7** `\media{filename=…}` / provenance on image payloads (THI-791);
   **0.3.8** heading `leading` / `space_before` / `space_after` (THI-810; weave pin unchanged);
   **0.3.9** heading leading cap 100 (`u32`, THI-813; weave pin unchanged).

---

## Relation to Tetration

| Tetration phase analog | Tessera phase |
| --- | --- |
| Layout v1 + writer | Phase 1–2 |
| `tet verify` | Phase 2 |
| `tet convert` | Phase 4+ import |
| Query / export views | Phase 3 exports |
| FFI / Python | Not planned v0 |

See [README — Relation to Tetration](../README.md#relation-to-tetration).
