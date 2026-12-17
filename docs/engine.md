# Tessera reference engine — architecture

**Status:** architecture reference. The v0 engine through Markdown/HTML import,
export views, vault, preview/PDF (Chromium + native print IR), edit, history,
and D23 pack overlays is implemented; layout v1 additions are planned in
[structure_v1.md](structure_v1.md). Native PDF via `ariadnes-weave` landed in
crate **0.2.0** (feature `native-pdf`); pack authoring (D23) lands in **0.2.5**;
category fonts (THI-360) in **0.2.6**; master pack TOML + pack-aware LSP (THI-367 /
THI-369) in **0.2.7**; figure title/caption + underline print bridge (THI-349) in
**0.2.8**; resume Tessprek/print (`\row` / `\icon` / indent / multi-arg `\phrase`,
THI-324) in **0.2.9**; long-doc print (`\toc` / `\lof` / `\lot` / `\columns`, chrome,
hyphen, outline — THI-390..395) in **0.2.10**; per-chunk `align`, live `{heading}`
chrome, and `\footnote` / `\endnote` (THI-398 / 409 / 396) in **0.2.11**. Native
PDF in **0.2.12** pins **`ariadnes-weave` 0.2.14** (in-column headings / `\box` / math /
tables; THI-416). **0.3.0** makes native the CLI PDF default (THI-350); Chromium is `--backend chromium`.
**0.3.1** pins weave **0.2.15** (section `body_size` / THI-435) and seals
`[[Note#Section]]` to the heading `chunk_id` (THI-439). **0.3.2** pins weave
**0.2.16** and ships mid-doc `\size` / `size_milli_pt` through Tessprek, print
IR, and HTML (THI-714 / THI-715). **0.3.3** dedupes coextensive nested
`\font`/`\size` extract so face+pt round-trips (THI-723). **0.3.4** pins weave
**0.2.17**: native `[page.setup]` page size / side margins / footer chrome, and
pack `weave.css` after `weave.toml` (theme `print.css` stays Chromium).
**0.3.5** pins weave **0.2.18** and adds `PdfColorOverlay` (page background,
text, and accent) on the native path without rewriting the pack (THI-771).
**0.3.6** pins weave **0.2.19**. A figure can carry `title_align`,
`caption_align`, `scale_milli`, and `crop`; PDF export maps them and leaves
the image bytes whole (THI-778 / THI-785). **0.3.7** seals optional
`filename` / `provenance` on image payloads and projects them through
Tessprek `\media{…}` (THI-791). **0.3.8** stores optional heading
`leading_milli`, `space_before_pt`, and `space_after_pt` (THI-810). **0.3.9**
raises the leading cap from 2.40 to 100 (`800..=100000` thousandths on a
`u32`; THI-813). **0.3.10** allows those three spacing keys on `paragraph`,
`blockquote`, `list_item`, and `callout` (keeping `body_size` heading-only) and
pins weave **0.2.21** to paint section and per-block spacing in native PDF
(THI-815); HTML ignores them.

This doc sits **between** the wire spec and the user-facing CLI: how bytes become documents, how documents become exports, and what is **not** in the engine (GUI, query stack, Tetration dependency).

| Layer | Doc |
| --- | --- |
| Bytes on disk | [layout_v0.md](layout_v0.md) |
| Decoded views | [exports.md](exports.md) |
| CLI commands | [cli.md](cli.md) |
| Design choices | [decisions.md](decisions.md) |
| Layout v1 semantics | [structure_v1.md](structure_v1.md) |
| Security | [security.md](security.md) |

---

## What “the engine” is

The **Tessera engine** is the reference library (`tessera_doc`) that:

1. **Reads and writes** sealed `.tes` files (mmap, index lookup, payload slice).
2. **Validates** on-disk health (`verify`).
3. **Imports** foreign formats into chunks **once** (`io::import`, `io::bib`).
4. **Exports** decoded views for humans and models (`io::export`).
5. **Resolves** cross-document links across a vault (`vault`).
6. **Renders** semantic HTML with external templates/themes and PDF
   (`render`: serve, Chromium print, optional native print IR).
7. **Applies** editor/agent changes through typed compile/verify/replace (`edit`)
   and content-addressed history (`history`).

It is **not**:

- A GUI or workspace (future product on top; name TBD).
- The Tetration tensor query engine (`tet query`, reductions, GPU).
- A dependency on the `tetration` crate.

The CLI binary (`src/bin/tes.rs`) is a thin wrapper around `tessera_doc::cli::run`.
The LSP binary (`src/bin/tes_lsp.rs`) is a thin wrapper around `tessera_doc::lsp::run`
(open/change/diagnostics/hover + `tessera.write` / willSave write-back). See
[lsp.md](lsp.md).

---

## Layer model

```text
┌─────────────────────────────────────────────────────────────┐
│  tes CLI  (src/bin/tes.rs → tessera_doc::cli::run)          │
│  tes-lsp  (src/bin/tes_lsp.rs → tessera_doc::lsp::run)      │
└───────────────────────────────┬─────────────────────────────┘
                                │
┌───────────────────────────────▼─────────────────────────────┐
│  Domain layer (document semantics)                          │
│  io/ (import · export · bib) · vault/ · edit/ · history/    │
│  render/ (template · preview · pdf · print) · lsp/          │
└───────────────────────────────┬─────────────────────────────┘
                                │
┌───────────────────────────────▼─────────────────────────────┐
│  Catalog layer (document model in one file)                 │
│  catalog/ — session writer, chunk payloads, link table, THST│
└───────────────────────────────┬─────────────────────────────┘
                                │
┌───────────────────────────────▼─────────────────────────────┐
│  Container layer (sealed chunked file)                      │
│  layout/ · verify/ · repair? · argus-chunk (LE + codecs)    │
│  superblock, TIDX, THST, bounds, codecs                     │
└───────────────────────────────┬─────────────────────────────┘
                                │
                                ▼
                         .tes bytes on disk
```

**Rule:** upper layers call lower layers; container code never imports Markdown parsers or HTML templates.

---

## Module map

| Module | Responsibility | Spec / doc |
| --- | --- | --- |
| `layout` | `SuperblockV0`, mmap open, region bounds, magic/version checks | [layout_v0.md](layout_v0.md) |
| [argus-chunk](https://crates.io/crates/argus-chunk) | Little-endian primitives, `align8`, raw/zstd codecs | external crate |
| `catalog::index` | `TIDX` header + 48-byte entries | [layout_v0 — chunk index](layout_v0.md#chunk-index-region) |
| `catalog::document` | Document catalog JSON parse/serialize | [layout_v0 — catalog](layout_v0.md#document-catalog) |
| `catalog::link` | `TLNK` table read/write | [layout_v0 — link table](layout_v0.md#link-table-optional) |
| `catalog::chunk` | Text/cite payload encode/decode | [layout_v0 — chunk types](layout_v0.md#chunk-types) |
| `catalog::history` | Optional `THST` footer (wire) | [layout_v0 — footer](layout_v0.md#optional-history-footer-v0) |
| `catalog::session` | `TesWriterSession` — seal one `.tes` | Phase 1 |
| `verify` | Layout health, findings, formatters | [cli — verify](cli.md#tes-verify) |
| `io::export` | `--raw`, `--ai-text`, `--chunks-jsonl`, … | [exports.md](exports.md) |
| `io::import` | `--markdown`, `--html` | [decisions](decisions.md) |
| `io::bib` | BibTeX / CSL-JSON bibliography interchange | [exports.md](exports.md#bibliography) |
| `vault` | Multi-file link resolve, backlinks, search (scan / Tantivy) | Phase 5 / THI-223 |
| `render` | Template packs (D23 overlays), `tes serve`, native PDF (default), Chromium PDF, print IR → weave | Phase 7 / 0.2.0; D23 in 0.2.5+; category fonts 0.2.6; master pack + LSP 0.2.7; caption/underline 0.2.8; resume row/icon/indent 0.2.9; long-doc toc/columns/chrome/lof 0.2.10; align/heading/footnotes 0.2.11; 0.2.12 weave 0.2.14 in-column mixed blocks; 0.3.0 native PDF default; 0.3.1 section size + `#` wikilinks; 0.3.2 mid-doc `\size` / `size_milli_pt`; 0.3.3 nested `\font`/`\size` extract dedupe; 0.3.4 weave 0.2.17 page setup + `weave.css`; 0.3.5 weave 0.2.18 color overlay; 0.3.6 weave 0.2.19 per-figure align, scale, and crop; 0.3.7 `\media{filename=…}` / provenance (THI-791); 0.3.8 heading leading and paragraph spacing (THI-810); 0.3.9 heading leading cap 100 (THI-813) |
| `edit` | Tessera Markdown + typed safe mutation | Layout v1 |
| `history` | save/log/diff/blame/pending/`merge-file` over THST | M10 |
| `cli` | Clap surface + command runners for `tes` | [cli.md](cli.md) |
| `lsp` | `tes-lsp` Tessprek language server (stdio) | [lsp.md](lsp.md) |

Crate-root aliases keep `tessera_doc::{export,import,bib,pdf,preview,template}`
(and `print` when `native-pdf`) resolving to the `io` / `render` submodules.

`repair/` is **optional** post–v0 (Tetration parity); not in the module tree.

---

## Read path

```mermaid
flowchart LR
    P["path.tes"] --> M{"OpenMode"}
    M -->|Mmap| MM["layout::open_mmap"]
    M -->|Copy| CP["layout::open_owned"]
    MM --> S["parse SuperblockV0"]
    CP --> S
    S --> C["catalog: JSON + TIDX + TLNK"]
    C --> I["index row → payload_offset"]
    I --> SL["slice payload bytes"]
    SL --> X["io::export view or info summary"]
```

**Steps (library):**

1. **`layout::open_image`** — mmap (`OpenMode::Mmap`, default) or
   `fs::read` (`OpenMode::Copy`) into a [`FileImage`](../src/layout.rs).
2. **`layout::read_superblock_v0`** — validate `TESS`, version `0`, offsets.
3. **`catalog::read_catalog`** — optional JSON blob → `DocumentCatalog`.
4. **`catalog::read_index`** — parse `TIDX` header + fixed entries.
5. **`catalog::read_link_table`** — optional `TLNK` entries.
6. **Payload access** — `bytes[off..off+len]`; zstd decode if `codec = 1`.
7. **Consumers** — `tes info` summarizes; `io::export` decodes text headers + bodies.

Use **`TesFile::open_buffered`** / `--copy` for untrusted or network-backed
paths (see [security.md](security.md)).

Reads do **not** re-parse Markdown or HTML. Canonical text is already in chunk bodies.

### Fuzzing

`verify_bytes` is the fuzz entry point (in-memory; no mmap):

```bash
cargo install cargo-fuzz
rustup component add rust-src --toolchain nightly
mise fuzz              # or: cargo +nightly fuzz run verify_bytes
```

Needs **nightly** (`-Zsanitizer=address`). Corpus seeds live under
`fuzz/corpus/verify_bytes/` (`mise fuzz-reseed` from conformance fixtures).
Mutated corpus + crash artifacts are gitignored; `mise fuzz-clean` wipes them.
Optional CI smoke: `mise fuzz-build`.

---

## Write path

```mermaid
flowchart LR
    W["TesWriterSession::create"] --> SB["write superblock placeholder"]
    SB --> CAT["append catalog JSON"]
    CAT --> PAY["append chunk payloads"]
    PAY --> IDX["write TIDX + patch offsets"]
    IDX --> LNK["optional TLNK"]
    LNK --> SEAL["finalize superblock · optional THST"]
```

**Steps (library):**

1. **`TesWriterSession::create(path)`** — exclusive create; in-memory index rows.
2. **Catalog** — write JSON at planned offset; record in superblock fields.
3. **Chunks** — append payloads (text UTF-8 default raw); push index rows with `chunk_id`, type, offsets.
4. **Link table** — if links/cites added, write `TLNK` after catalog or before index (reference writer: before index).
5. **Chunk index** — write `TIDX` header + rows; set `chunk_index_offset/length` in superblock.
6. **Finalize** — rewrite superblock with final offsets; optional `THST` + set `flags & 1`.

Single-writer, sealed file — same concurrency model as Tetration ([layout_v0 — concurrency](layout_v0.md#concurrency-informative)).

Layout v1 mutation adds a short advisory per-file lock, source-hash recheck,
sibling temporary output, deep verification, and atomic replacement. Existing
mmap readers continue reading the old file until they reopen the replaced path.

**Import path** builds chunks in memory then calls the same session API (`io::import` → `session`).

---

## Export and import (domain layer)

| Direction | Module | Input → output |
| --- | --- | --- |
| **Export** | `io::export` | mmap’d `.tes` → UTF-8 view (stdout or file) |
| **Import** | `io::import` | foreign file → `TesWriterSession` → `.tes` |
| **Bibliography** | `io::bib` | BibTeX/CSL ↔ cite chunks |

Export **never** writes back to canonical chunks except via explicit re-import. Import **parses once** at boundary; see [decisions — parse once](../README.md#design-principles).

View contracts: [exports.md](exports.md). CLI flags: [cli.md](cli.md).

---

## Verify

`verify` sits in the container/catalog boundary (`verify::checks` + `verify::report`):

| Check | Layer |
| --- | --- |
| Magic, version, offset arithmetic | `layout` |
| Catalog JSON schema | `catalog` |
| `TIDX` / `TLNK` magic and entry bounds | `catalog` |
| Payload bounds, UTF-8 sample decode | `catalog` + `verify` |
| `THST` when flagged | `catalog::history` |

Report shape follows Tetration (`TetVerifyReport`-style): findings, severity, JSON/text formatters — implemented fresh in `tessera`, not imported from `tetration`.

---

## Relationship to Tetration

| Tetration | Tessera engine |
| --- | --- |
| `layout.rs` + `catalog/` | Same **pattern**, different superblock/index/catalog |
| `query/` (~100+ files) | **Absent** — replaced by `io::export` views |
| `convert/` (HDF5, NetCDF, Zarr) | **Absent** — replaced by `io::import` (MD, HTML) + `io::bib` |
| `export/zarr` | **Absent** — `io::export` text/HTML/JSONL |
| `verify/`, `repair/` | **Similar structure**, document-specific checks |
| `THST`, `TIDX` header, codec 0/1 | **Reuse ideas**; LE wire + codecs via [argus-chunk](https://crates.io/crates/argus-chunk) |

**No `tetration` dependency.** Shared wire lives in `argus-chunk`; domain layouts stay in each format crate ([decisions D7](decisions.md#tetration-wire-reuse)).

---

## v0 engine scope

**In:**

- `layout`, `catalog` (session, index, catalog JSON, text/media/slide/attachment chunks, THST wire)
- `verify` (basic + deep), `repair` (`tes repair` — THI-225: footer clear + drop OOB chunks)
- `io::export` (`--raw`, `--linear`, `--ai-text`, `--chunks-jsonl`, Markdown/HTML, bibliography, `--attachment`)
- `io::import` (Markdown, HTML), `io::bib`
- `vault`, `render` (serve + Chromium/native PDF; `/media/` images, `/attachment/` downloads), `edit`, `history` (M10: save/log/diff/blame/pending/merge-file/export-revs/checkout/textconv)
- `cli` + `tes` binary: info, verify, repair, export, import, link, vault, serve, edit-*, format, apply, save/log/diff/changelog/blame/pending/export-revs/checkout/textconv/merge-file

**Out (later):**

- Future GUI, CRDT, page tensors, non-Chromium PDF (THI-256)

---

## Public API sketch (library)

Embedders: `use tessera_doc::prelude::*;` or module paths under `io` / `render` / `edit` / …

| Type / fn | Role |
| --- | --- |
| `TesFile` | mmap’d open document |
| `TesWriterSession` | create / append / commit |
| `verify_tes_file` | health report |
| `export_view(path, ExportView::AiText)` | decoded projection |
| `import_markdown_v0` / `import_html_v0` | foreign → `.tes` |
| `cli::run` | full `tes` argv dispatch |

CLI / LSP binaries mirror these; no duplicate domain logic in `src/bin/tes.rs` or
`src/bin/tes_lsp.rs`.

---

## Testing strategy

| Layer | Tests |
| --- | --- |
| Container | Golden byte fixtures ([layout_v0 — fixtures](layout_v0.md#golden-fixtures-planned)) |
| Round-trip | write session → mmap read → same index/catalog |
| Export | golden `.txt` / `.jsonl` diffs |
| Verify | corrupt fixtures → exit 1, expected findings |
| Import | MD → tes → export MD structure |

---

## See also

- [roadmap.md](roadmap.md) — phase order and first issues
- [format-comparison.md](format-comparison.md) — why HTML is export, not canonical
- [glossary.md](glossary.md) — terms
