# Print IR (`ariadnes-weave`)

**Status (Tessera 0.3.10):** prose print-tree builder + CLI `--backend native`
default (THI-288 / THI-290 / THI-294 / THI-350). Spec + D21 accepted. Pins
**`ariadnes-weave` 0.2.21**. Per-figure `scale_milli`, `crop`, `title_align`,
and `caption_align` map from `FigureRef` (THI-778 / THI-785); paint clips the
existing PNG or JPEG. **0.3.5** pins weave **0.2.18** and applies an optional
`PdfColorOverlay` (background, text, accent) after pack layout (THI-771).
Requires **`ariadnes-weave` ≥ 0.2.17** for the earlier geometry
(`TextRun.size_milli_pt` for mid-doc `\size` —
THI-714 / THI-715; optional `Heading.body_size` for per-section body size —
THI-435; pack `[page.setup]` margin / per-side margins / `body_pt` /
`leading_factor` / `page_size` / `footer_inset` / page-number format and align —
THI-722 / THI-763; pack `weave.css` subset after those knobs — THI-767;
plus 0.2.14 in-column headings / titled bands / math / tables inside `Columns`;
titled-band `PrintBlock::Callout`; `[body].line_numbers`; roman/arabic `{page}`
+ even/odd chrome; per-block `text_align`, live `{heading}` chrome,
`PrintBlock::Note` footnote band / endnote dump; long-doc: page chrome,
hyphen/widows, `TocEntry`, `/Outlines`, `Columns`, figure/table `dest_id` since
0.2.10; resume densify / N-pane `Row` / authored indent since 0.2.9; figure
title/caption IR + `style.underline` since 0.2.8; quote italic + aesthetic knobs
since 0.2.7; `TextRun.face` pins since 0.2.2; category default fonts via
`[text|heading|quote|cite].font` in pack `weave.toml` — THI-360). Pack
`fonts.toml` → `EmitOptions::pinned_faces`, `weave.toml` → layout knobs, then
optional `weave.css` (D23). Theme `themes/print.css` stays HTML / Chromium.
Caption/underline bridge (THI-349) maps figure fields and inline underline into
weave. THI-324 maps sealed `TextRole::Row`, `\icon` Font spans, and
`\block{indent=N}` into weave `PrintBlock::Row` / run indent; `--theme-id resume`
selects weave `resume@0`. THI-316 long-doc slice maps `\toc` / `\lof` / `\lot` /
`\columns` (+ pack chrome / wrap knobs) into weave TOC/columns/outline/float
dests. THI-398 maps per-chunk `align=` into weave `text_align`. THI-396 maps
`\footnote{…}` / `\endnote{…}` to weave `PrintBlock::Note` and `TextRun.note_id`
(page-bottom band vs end dump; collision with footer chrome is weave THI-410).
THI-414 / THI-412 map `\box{kind=…}` onto one
`PrintBlock::Callout` (kind is IR-only). Pack `[body].line_numbers` (THI-415) and
`[page.numbers]` / `align_even` (THI-413) overlay via `weave.toml`. THI-435 maps
heading `TextHeader.body_size` / Tessprek `\block{size=N}` via
`PrintBlock::heading_dest_sized`. **0.3.8** stores heading `leading_milli`,
`space_before_pt`, and `space_after_pt` (THI-810) on the text chunk. **0.3.10** pins weave **0.2.21**, allows `leading_milli`, `space_before_pt`,
and `space_after_pt` on `paragraph`, `blockquote`, `list_item`, and `callout`
in addition to `heading` (THI-815), and forwards them via
`PrintBlock::heading_section` / `PrintBlock::with_spacing` / `PrintBlock::List`.
Layout quality beyond prose (THI-291+ tables/math/decks; OS fonts THI-311)
continues in **`ariadnes-weave`** / Tessera under epic THI-256 / THI-316.

Tessera builds the IR from `.tes` (`render::print`) and calls the crate
(`ariadnes_weave::emit_pdf`). Cargo feature `native-pdf` (default) gates the
dependency; optional `weave-cjk` / `weave-emoji` / `weave-icons` pass through.

Related: [decisions — Print IR](decisions.md#print-ir-and-pdf-source-of-truth),
[exports — PDF](exports.md#--pdf), [roadmap](roadmap.md).

---

## Why

HTML + CSS + Chromium print is a fine **preview** path, but pagination is not
Tessera-owned. Markdown→PDF toolchains are worse: same prose, different page
breaks every converter. Native PDF should be a **replayable literary
unfolding**: same `.tes` + same **print profile** version → same pagination.

---

## Layers (updated)

| Layer | Owner | Role |
| --- | --- | --- |
| Structure | `.tes` wire | Canonical chunks, spans, media, catalog |
| Print IR | Tessera → `ariadnes-weave` | Pagination-ready tree (this doc) |
| Print profile | `ariadnes-weave` (+ Tessera ids) | Page size, margins, fonts, break policy (`print`, `manuscript`, later `deck`) |
| PDF bytes | `ariadnes-weave` | Laid-out pages |
| HTML + CSS theme | Tessera template packs | Browser preview / interchange (`tes serve`, `--html`) |

**PDF source of truth for layout** = print IR + profile, plus pack `weave.toml`
and optional `weave.css` written onto weave knobs. Theme CSS does not drive
native PDF. **HTML** remains the browser sink.

`tes export --pdf` defaults to native (`--backend native`) since 0.3.0
(THI-350). Chromium HTML-print is `--backend chromium`.

---

## Non-goals

* CSS layout engine / WeasyPrint clone
* Typst (or LaTeX) as canonical authoring
* Editable / round-trippable PDF
* Pixel parity with Chromium deck CSS Grid
* Storing pagination in the `.tes` wire

---

## Pipeline

```text
.tes  --(tessera-doc)-->  PrintDocument + PrintProfileId
                              |
                              v
                      ariadnes-weave
                              |
                              v
                           PDF bytes
```

`tes serve` / `--html` unchanged:

```text
.tes  -->  semantic HTML + theme CSS  -->  browser
```

---

## Type sketch (v0)

Names are illustrative; the crate may rename modules. serde names stay stable
once published.

```rust
/// Top-level input to ariadnes-weave.
pub struct PrintDocument {
    pub meta: PrintMeta,
    pub profile: PrintProfileId,
    pub blocks: Vec<PrintBlock>,
}

pub struct PrintMeta {
    pub title: String,
    pub doc_kind: String,       // mirror catalog / superblock
    pub language: Option<String>, // BCP-47
    pub source_doc_id: Option<String>,
}

/// Stable id for a versioned profile (not a CSS file).
/// Examples: "print@1", "manuscript@1", "deck@1".
pub struct PrintProfileId {
    pub name: String,
    pub version: u32,
}

pub enum PrintBlock {
    Heading { level: u8, runs: Vec<TextRun>, break_before: BreakHint },
    Paragraph { runs: Vec<TextRun>, text_align: Option<TextAlign> },
    List { ordered: bool, items: Vec<ListItem>, text_align: Option<TextAlign> },
    Code { lang: Option<String>, text: String },
    Quote { runs: Vec<TextRun>, text_align: Option<TextAlign> },
    Table { rows: Vec<TableRow> },
    Figure {
        image: PrintImage,
        alt: String,
        title: Vec<TextRun>,   // above image; empty = none (weave figure title band)
        caption: Vec<TextRun>, // weave `[caption]` knobs own italic/size/band
        placement: FigurePlacement,
        scale_milli: Option<u32>,          // 1000 = fitted size (weave ≥ 0.2.19)
        crop: Option<FigureCrop>,          // basis points; paint clips, bytes stay whole
        title_align: Option<LabelAlign>,   // start | center | end
        caption_align: Option<LabelAlign>,
    },
    Math { display: bool, latex: String },
    Slide {
        layout_id: String,
        regions: Vec<SlideRegionContent>,
    },
    /// Sealed layout chunk (D24): closed `place` / `vspace` / `rule` ops.
    Layout {
        ops: Vec<LayoutOp>,
    },
    /// Footnote / endnote def (THI-410). Not painted in body flow.
    /// Field is `note_kind` (serde internal tag already uses `kind`).
    Note { id: String, note_kind: NoteKind, runs: Vec<TextRun> },
    /// Explicit author/export break (e.g. chapter boundary).
    Break(BreakHint),
}

/// One closed layout op inside `PrintBlock::Layout` (D24).
pub enum LayoutOp {
    Place { skip: PlaceSkip, runs: Vec<TextRun> },
    Vspace { amount: VspaceAmount },
    Rule { width: RuleWidth },
}

pub struct TextRun {
    pub text: String,
    pub style: InlineStyle, // strong/em/code/link/cite flags; no free CSS
    /// Optional pin id for `EmitOptions::pinned_faces` (host TTF).
    /// Tessera prose runs leave this `None` (Liberation style mapping).
    pub face: Option<String>,
    /// Marker → `PrintBlock::Note.id` (THI-396 / 410).
    pub note_id: Option<String>,
}

pub enum BreakHint {
    None,
    /// Prefer new page (soft).
    Page,
    /// Always new page (e.g. manuscript H1).
    PageAlways,
    /// Keep with following block (heading + first lines).
    KeepWithNext,
}

pub enum FigurePlacement {
    Flow,
    FloatNear,
    // extend carefully; no freeform x/y
}

pub struct PrintImage {
    pub bytes: Vec<u8>,
    pub media_type: String, // image/png, image/jpeg, …
    pub width_px: Option<u32>,
    pub height_px: Option<u32>,
}
```

### Profiles (policy, not CSS)

| Profile | Intent | Break policy (v0) |
| --- | --- | --- |
| `print` | Academic / long-form | Soft page breaks; headings `KeepWithNext` |
| `manuscript` | Beta-reader | H1 → `PageAlways`; Courier-like mono; double-spaced metrics |
| `deck` | Slides (later) | One slide block → one page; region slots, not CSS Grid |

Profile **version** bumps when pagination rules change so fixtures can pin
`manuscript@1` vs `manuscript@2`.

---

## Determinism

**Guarantee (target):** for fixed `PrintDocument` bytes (or canonical
serialization) + fixed `PrintProfileId` + fixed crate version + pinned fonts,
PDF output is **byte-identical** (preferred) or **structurally identical**
(same page count, same text per page) if PDF object order must vary.

**Literary unfolding:** manuscript chapter/scene breaks land the same way every
export — the anti-Markdown-PDF property.

Font files used by a profile are **crate-bundled or explicitly hashed** inputs,
not “whatever is on the system,” for CI stability.

### Host-pinned faces (`ariadnes-weave` ≥ 0.2.2)

`emit_pdf` is `emit_pdf_with(..., EmitOptions::bundled_only())`: sealed
Liberation (plus optional `icons` / future `cjk` / `emoji` packs). Embedders
can pin host TTFs and select them per run:

```rust
let opts = EmitOptions::bundled_only().with_pinned_face("ui", ttf_bytes);
// TextRun::pinned("…", "ui")  or  TextRun { face: Some("ui".into()), … }
let pdf = emit_pdf_with(&doc, &opts)?;
```

Unknown pin ids fail emit (`WeaveError::Font`). Pins are stable inputs (sorted
ids + fixed bytes), so fixtures stay deterministic — this is not OS fontconfig
lookup (that remains later / THI-311).

**Tessera today:** `InlineKind::Font { font_id }` maps to weave `TextRun.face`
(D23 / THI-356). The CLI native path loads pack `fonts.toml` into
weave `EmitOptions::pinned_faces` and pack `weave.toml` into layout knobs, then
optional `weave.css`, when a template pack is resolvable; otherwise
`EmitOptions::bundled_only()`.
Optional category defaults (`[text|heading|quote|cite].font` pin ids) apply when
`TextRun.face` is unset; explicit `\font{id}{…}` / `TextRun.face` still wins
(THI-360).

### Page setup (`[page.setup]`, weave **0.2.17**)

Pack `weave.toml` `[page.setup]` and master `tessera.toml` `[weave.page.setup]`
merge onto weave `DocumentSetupKnobs`. Absent keys keep the profile. Do not
rename keys.

| Key | Meaning |
| --- | --- |
| `margin` | Uniform inset in points. Fills any side still unset. Must be `> 0` |
| `margin_left` / `margin_right` / `margin_top` / `margin_bottom` | Per-side inset in points. An explicit side wins over `margin`. Must be `> 0` |
| `body_pt` / `leading_factor` | Body size and leading factor (`leading = body_pt × factor`) |
| `space_before` / `space_after` | Paragraph gap before / after. `0` is kept |
| `page_size` | `letter`, `a4`, `widescreen-16x9` |
| `footer_inset` | Footer baseline in points from the bottom edge. Omitted keeps the bundled footer baseline |
| `page_number_format` | `hidden`, `number`, `number_of_total`, `page_n`, `dash` |
| `page_number_align` | `left`, `center`, `right` (`start` and `end` accepted) |

### Pack `weave.css` (weave subset, not a theme)

After those knobs are merged, native export reads an optional CSS file and
calls `ariadnes_weave::parse_css`, then `CssStylesheet::apply`, before
`emit_pdf_with`. TOML is the base. CSS is the overlay. `emit_pdf_with`
re-resolves profile metrics from `[page.setup]`, so page size, margins, body
size, and leading have to land on the knobs (which `apply` does).

Convention: manifest field `weave_css`, or `weave.css` at the pack root when
that file exists. This is not `themes/print.css`. Theme stylesheets stay on
the HTML / Chromium path and are not passed to `parse_css`.

Selectors: `@page`, `body`, `p`, `h1`–`h6`, `blockquote`, `code`, `table`.
Properties: `font-family`, `font-size`, `line-height`, `color`, `background`,
`margin`, `padding`, `border`, `text-align`. Anything else is a `CssError` and
fails the export with that parser error. Borders and non-body backgrounds
warn. One style per tag — not a CSS engine.

### Page chrome (`ariadnes-weave` path / THI-392)

Pack `weave.toml` (or master `[weave.page.*]`) merges onto weave page knobs:

| Key | Meaning |
| --- | --- |
| `[page.footer].enabled` / `format` / `align` | Page-number footer (`{page}`, `{pages}`, `{title}`, `{heading}`) |
| `[page.header].*` | Running header (bundled off; same tokens) |
| `[page.content].top_clearance` / `bottom_clearance` | Reserve when header/footer enabled |

`resume@0` densify still forces header+footer off. `{heading}` is the last H1/H2 whose first content line is on this page or earlier (THI-409). See weave `docs/layout-knobs.md` (Page chrome).

### Wrap / hyphenation (`ariadnes-weave` path / THI-394)

Pack `weave.toml` `[wrap]` merges onto weave prose wrap knobs:

| Key | Meaning |
| --- | --- |
| `hyphenate` | Soft-hyphenate ASCII letter words (bundled `true`; resume densify off) |
| `orphan_lines` / `widow_lines` | Min lines glued at paragraph start / end |
| `[indent].step` | Narrow the measure for smoke (e.g. `48` with chunk indent) |

See `fixtures/packs/hyphen_on` vs `hyphen_off` + `fixtures/samples/hyphen_dense.tes`.

### In-document TOC (THI-390) vs PDF outline (THI-393)

Tessprek `\toc` / `\toc{…}` seals as `TextRole::Toc` (live marker). Print expands
from heading chunks into `PrintBlock::TocEntry` lines: section numbers + nested
band indent (default on), dotted leaders (`leaders`, default on), page digits
flush-right (weave-resolved when `page_numbers` is on), and `dest_id` /
heading `h-{chunk_id}` for clickable GoTo. See `docs/tessprek.md` and
`fixtures/samples/manuscript_chapters.tes` (Contents after front matter).

Native PDF also emits a **sidebar outline** (`/Outlines`) from the same heading
`dest_id`s (THI-393): bookmark tree in the reader, not body content. Distinct
from vault hub / Tesscriptor TOC panes. Outline includes every heading with a
resolvable dest; `\toc depth` only filters the in-body list.

Smoke with page chrome (TOC + bookmarks):

```bash
mkdir -p tmp/thi-393-smoke
cargo run -q --bin tes --features native-pdf -- export \
  fixtures/samples/manuscript_chapters.tes \
  --pdf \
  --template-root fixtures/packs --template page_chrome \
  -o tmp/thi-393-smoke/manuscript_chapters__page_chrome.pdf
```

### List of figures / tables (THI-395)

Tessprek `\lof` / `\lot` (and braced attrs) seal as `TextRole::Lof` /
`TextRole::Lot` (live markers). Print expands float **titles** (default
`source=title`; untitled omitted) — or captions when `source=caption` — into
`PrintBlock::TocEntry` lines with `Figure N.` / `Table N.` prefixes,
optional leaders / page digits, and `f-{chunk_id}` / `t-{chunk_id}` destinations
on the float blocks. See `docs/tessprek.md` and
`fixtures/samples/lists_of_floats.tes`.

```bash
mkdir -p tmp/thi-395-smoke
cargo run -q --bin tes --features native-pdf -- export \
  fixtures/samples/lists_of_floats.tes \
  --pdf \
  --template-root fixtures/packs --template page_chrome \
  -o tmp/thi-395-smoke/lists_of_floats__page_chrome.pdf
```

### Body columns (THI-391)

Tessprek `\columns` / `\columns{n=… gap=… align=…}` … `\endcolumns` seals as
`TextRole::Columns` / `ColumnsEnd` (empty markers). Print folds the intervening
chunks into weave `PrintBlock::Columns { count, gap, children, text_align }` —
continuous newspaper flow, not `\row` meta panes. Pack `weave.toml` may set
`[body_columns] gap=…` and `[paragraph] text_align` as the **document fallback**.
Per-chunk Tessera `TextHeader.align` maps `Start→Left`, `End→Right`, `Center`,
`Justify` onto weave `text_align`. `\columns{align=justify}` is a region default
for children that omit their own align. Quotes stay flush start unless the chunk
or enclosing columns set align. Samples: `fixtures/samples/article_columns.tes`
(count/gap smoke) and `fixtures/samples/mixed_align.tes` (THI-398 mixed align).

```bash
mkdir -p tmp/thi-398-smoke
cargo run -q --bin tes --features native-pdf -- export \
  fixtures/samples/mixed_align.tes \
  --pdf \
  -o tmp/thi-398-smoke/mixed_align.pdf
```

```bash
mkdir -p tmp/thi-391-smoke
for pack in columns_left columns_justify; do
  cargo run -q --bin tes --features native-pdf -- export \
    fixtures/samples/article_columns.tes \
    --pdf \
    --template-root fixtures/packs --template "$pack" \
    -o "tmp/thi-391-smoke/article_columns__${pack}.pdf"
done
```

---

## Tessera mapping (prose MVP)

| `.tes` | Print IR |
| --- | --- |
| Text `heading` level N | `Heading { level: N, dest_id: h-{chunk_id}, body_size?, … }` via `heading_dest_sized`; optional `body_size` from `TextHeader` / `\block{size=N}` (THI-435 / weave 0.2.15); level 1 + `manuscript` → `PageAlways` |
| Text `toc` | Expanded `TocEntry` lines (+ optional title paragraph); not a frozen sealed list |
| Text `columns` / `columns_end` | Folded into `PrintBlock::Columns` (THI-391 / THI-416); headings, `Callout`, tables, and display math stay in-column at weave 0.2.14; figures / TOC / rows / notes still span; optional `text_align` region default (THI-398); distinct from `Row` |
| `paragraph` / quote / code / list | Matching blocks; optional `text_align` from `TextHeader.align` (THI-398); inline spans → `TextRun` styles |
| Text chunk `title` | `Paragraph` with `style.strong` (label stand-in; no non-figure title IR) |
| Text chunk `caption` | `Paragraph` with `style.emphasis` (stand-in; weave `[caption]` is figure-only) |
| Figure title | `Figure.title` runs (plain; weave title band / `title_text_align`). Optional `title_align` overrides the in-band align (THI-778, weave ≥ 0.2.19) |
| Figure caption | `Figure.caption` plain runs; weave `[caption]` knobs (italic/size/band). Optional `caption_align` overrides the in-band align |
| Inline `Quote` | `style.emphasis` |
| Inline `Math` | `style.code` (latex/source visible; true inline math IR still weave gap) |
| Inline `Underline` | `style.underline` (ariadnes-weave ≥ 0.2.8) |
| `--chapter N` | Emit only that H1 slice (same rules as export) |
| Structured table | `Table` (IR mapped; layout quality THI-291) |
| Figure + image | `Figure` (title + caption + placement; float THI-291). Optional `scale_milli` and `crop` (THI-785, weave ≥ 0.2.19) clip and size the existing PNG or JPEG |
| Math role / inline math | Display math role → `Math { latex }`. Inline `Math` spans → `style.code` stopgap (THI-349); real inline math runs still open on weave |
| Slide chunk | `Slide` (IR mapped; richer regions THI-293) |
| Layout chunk (`place` / `vspace` / `rule`) | `Layout` (D24 / THI-363) — see [decisions.md — D24](decisions.md) |
| Cite / quote / ref chunks | Mapped (THI-348): `\quote` → `Quote`; biblio stub → numbered `Paragraph`; `\ref` → short `Paragraph`; trailing `References` when biblio stubs exist |
| Inline `Citation` spans | Rewritten to `[n]` / `[@key]` with `style.cite` (same numbering as HTML/Markdown) |
| Inline `Note` spans | Marker run with `note_id` + `PrintBlock::Note` def (footnote band / endnote dump; THI-396 / 410) |
| Attachment chunks | Skipped (not prose) |
| THST / pending | Ignored for print body (sealed body only) |

---

## CLI

```bash
tes export doc.tes --pdf -o out.pdf                  # ariadnes-weave (default)
tes export doc.tes --pdf -o out.pdf --backend chromium # HTML print
```

Default is `native` since 0.3.0 (THI-350); both backends ship since 0.2.0
(`ariadnes-weave` **0.2.15+** for section `body_size`;
**0.2.14+** for in-column headings/bands/math/tables;
**0.2.11+** for per-block align / `{heading}` / notes;
**0.2.10+** for long-doc chrome / hyphen / TOC / columns / outline / float dests;
**0.2.9+** for resume densify / Row / indent; **0.2.8+** for figure title/caption
+ underline; category fonts + aesthetic knobs since 0.2.7). Native CLI uses
bundled faces plus optional pack `fonts.toml` pins, `weave.toml` knob overlays,
and `weave.css` (after the TOML) when `--template` / `--template-root` resolve
a pack. `themes/print.css` is the Chromium/HTML stylesheet only.
See [Host-pinned faces](#host-pinned-faces-ariadnes-weave--022) for the library
pin path.

---

## Implementation order

1. This sketch + D21 (THI-288) — done
2. Scaffold `ariadnes-weave` (THI-289) — done
3. Tessera print-tree builder, prose (THI-290) — done (0.2.0)
4. Pagination + CLI wiring (THI-294) — done (0.2.0); native default (THI-350) — done (0.3.0)
5. Deterministic fixtures (THI-292) — done in weave; tables/figures/math (THI-291); decks (THI-293); fonts (THI-307/308); host pins via `EmitOptions` (weave 0.2.2 / Tessera 0.2.1); pack `fonts.toml` + `\font` (Tessera 0.2.5 / THI-356); category fonts (Tessera 0.2.6 / THI-360); layout blocks (D24 / THI-362..363); caption/underline bridge (Tessera 0.2.8 / weave 0.2.8 / THI-349); resume row/icon/indent (Tessera 0.2.9 / weave 0.2.9 / THI-324); long-doc toc/columns/chrome/lof (Tessera 0.2.10 / weave 0.2.10 / THI-390..395); per-chunk align + `{heading}` + footnotes (Tessera 0.2.11 / weave 0.2.11 / THI-398 / 409 / 396); in-column mixed blocks (Tessera 0.2.12 / weave 0.2.14 / THI-416); native CLI default (Tessera 0.3.0 / THI-350); section body size + `#` wikilink chunk ids (Tessera 0.3.1 / weave 0.2.15 / THI-435 / THI-439); mid-doc `\size` / `size_milli_pt` (Tessera 0.3.2 / weave 0.2.16 / THI-714 / THI-715); page setup + pack `weave.css` (Tessera 0.3.4 / weave 0.2.17 / THI-763 / THI-767); native color overlay (Tessera 0.3.5 / weave 0.2.18 / THI-771); per-figure align, scale, and crop (Tessera 0.3.6 / weave 0.2.19 / THI-778 / THI-785)
