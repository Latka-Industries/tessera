# Tessprek (Tessera Markdown) v2

**Status:** locked sketch (THI-318), implemented. `.tes` stays the canonical,
sealed container; Tessprek is a **lossy editor-buffer projection** only —
`edit_write` / `apply` always recompile back through `.tes` verification, they
never treat a Tessprek buffer as a source of truth by itself.

Related: [cli.md — Mutation protocol](cli.md#mutation-protocol),
[lsp.md](lsp.md), [decisions.md](decisions.md).

---

## Design

Tessprek v2 is a **hybrid**: plain CommonMark/GFM for anything Markdown
already expresses well, and small LaTeX-lite **brace commands** (not fenced
`tessera` blocks, not HTML comments) for the handful of structured chunk types
Markdown has no syntax for.

| Content | Wire form |
| --- | --- |
| Heading, paragraph, list, blockquote, table, math, fenced code | Plain Markdown |
| Figure, biblio cite, quote, ref, slide, layout, toc, attachment, labeled box | `\figure{…}` / `\cite{…}` / `\quote{…}` / `\ref{…}` / `\slide{…}` / `\layout{…}` / `\toc{…}` / `\attach{…}` / `\box{…}` |
| Inline bibliography markers | `\cite{key}` in prose → `InlineKind::Citation` |
| Footnote / endnote | `\footnote{body}` / `\endnote{body}` in prose → `InlineKind::Note` (THI-396). Marker is a ZWSP in the sealed body; encode restores the command. Native print maps to weave `PrintBlock::Note` + `TextRun.note_id`. Note body is plain text in v1 (no nested Tessprek). |
| Pack-pinned font | `\font{font_id}{text}` → `InlineKind::Font` (seals; multiple pins/scripts OK in one paragraph) |
| Mid-document size | `\size{N}{text}` (N = whole points) → `InlineKind::Font` with `size_milli_pt`; nest inside `\font` for face + size (THI-714 / **0.3.2**, weave **0.2.16**). Coextensive nest extracts as **one** pending (THI-723 / **0.3.3**) |
| Named FA icon | `\icon{name}` → same Font seal (`fab`/`fas` + glyph); encode prefers `\icon` when known |
| Pack phrase (expand) | `\phrase{key}{arg…}` → ordinary Tessprek at format (lossy; not sealed). `{arg}`/`$1` and `{argN}`/`$N` |
| Text attrs that can't live in Markdown (`class` / `lang` / `align` / `title` / `caption`) | Optional `\block{…}` immediately before the Markdown block |
| Document header | `\tessera{format=tessprek version=2 source-hash=… [doc meta…]}` |
| Reading order | `\ids{1,2,3,6,7}` (flat list, regenerated on every encode) |
| Media payloads | `\media{…}` multiline (id / media_type / sha256 / width / height) |

There is **no** per-block `\id{N}`, **no** HTML comments, and **no** YAML
front matter. v1 (`<!-- tessera: … -->` / `<!-- tes chunk=N … -->`) is
retired — `decode_tessprek` rejects anything that isn't
`\tessera{… version=2 …}` (no dual-read).

### Example

```text
\tessera{
  format=tessprek
  version=2
  source-hash=9f2c…
  doc_kind=note
  title="Meeting notes"
}
\ids{1,2,3,4}
\media{
  id=5
  media_type=image/png
  sha256=9f2c…
  width=1600
  height=900
}

# Meeting notes

- Ship Tessprek v2\footnote{Inline notes are Tessprek, not Markdown `[^1]`.}
- Update docs

\figure{
  image=5
  placement=flow
  alt="Whiteboard photo"
  caption="Whiteboard"
}

\cite{
  label=Smith2024
  author="Ada Keller"
  title="Chunk-Oriented Document Containers"
  year=2020
}

\quote{
  target_chunk=2
  target_byte_start=0
  target_byte_end=42
  quote="The whiteboard sketch matches the locked design."
}
```

Chunk 5 (the `Image` payload the figure references) does not appear in
`\ids{}` — only the five projected reading-order chunk types
(text/figure/cite/slide/attachment) get an id slot. It is listed in
`\media{…}` with type/hash/dimensions so `media:5` is inspectable without
embedding bytes.

## Grammar

### Header

```text
\tessera{format=tessprek version=2 [source-hash=HEX] [doc_id=UUID]
         [doc_kind=note] [title="…"] [language=en] [cite_style_id=…]
         [theme_id=…] [template_id=…] [slug=…]}
\ids{ID[,ID…]}
[\media{ id=ID [filename=…] [media_type=…] [sha256=…] [width=N] [height=N] [provenance=…] }]
```

`format` + `version=2` are required. Everything else is optional:

| Key | Source | Notes |
| --- | --- | --- |
| `source-hash` | on-disk `.tes` SHA-256 | mutation gate (`edit_write`) |
| `doc_id` | catalog | UUID string |
| `doc_kind` | catalog | e.g. `note` |
| `title` | catalog | quoted when it contains spaces |
| `language` | catalog | BCP-47 |
| `cite_style_id` | catalog | display/export hint |
| `theme_id` / `template_id` | catalog | export/GUI hints |
| `slug` | catalog | vault-unique handle |

Encode (`edit_read` / `encode_tessprek`) projects these from the catalog when
present. Decode accepts known keys for editors/LSP (hover shows the fields) but
does **not** silently write them back into the `.tes` catalog — the sealed
catalog remains canonical. **Unknown keys** are an error in tes-lsp and
**refuse write** (so they are not silently dropped on round-trip). The header
may be **one line** or **multiline** (encode prefers multiline, one
`key=value` per indented line):

```text
\tessera{
  format=tessprek
  version=2
  source-hash=…
  doc_id=…
  title="…"
}
```

No YAML front matter. `tags` / `aliases` / `section` stay out of `\tessera{…}`.

Both `\tessera{…}` and `\ids{…}` are **required** for `decode_tessprek`
(strict): the tessera header must be the first non-blank content (one line or
a multiline block), and `\ids{}` must immediately follow (blank lines allowed
between). Optional `\media{…}` may follow `\ids{}` when the doc has figures.
`tes format` / `normalize_tessprek` is lenient — it accepts free Markdown with
no header at all and synthesizes one (preserving known `\tessera{…}` identity
keys when they were already present).

### Chunk = Markdown block, not line

Everything **between** brace commands (and the initial free run before the
first one, if any) is a contiguous Markdown region. It is parsed with the same
CommonMark-subset + GFM-tables parser `tes import --markdown` uses
(`parse_markdown_blocks`): a heading, a paragraph, each list item, a
blockquote, a fenced code block, a display-math block, and each GFM table
all become **one chunk each**, in document order. There is no way to declare
the "wrong" role — it's always inferred straight from the Markdown shape.

### `\ids{…}`

A flat, comma-separated, **reading-order** list of chunk ids for every body
block (text, figure *refs*, cites, slides, attachments) — one per block. Not
every chunk in the file: image *payloads* are omitted here. Freshly regenerated
on encode; decode errors if the count doesn't match the number of parsed blocks.

### `\media{…}`

Metadata for **image payload** chunks referenced by figures (not reading-order;
never in `\ids{}`). Same multiline shape as `\figure` / `\attach`: one attr per
line; a blank line between payloads when there are several:

```text
\media{
  id=7
  filename="hero.png"
  media_type=image/png
  sha256=…
  width=1
  height=1
  provenance="media:stub-1"

  id=12
  media_type=image/jpeg
  sha256=…
  width=800
  height=600
}
```

| Key | Notes |
| --- | --- |
| `id` | Image chunk id — target of `media:N` / `\figure{image=N}` |
| `filename` | Optional human basename (like `\attach`; sealed on `ImagePayload`, THI-791) |
| `media_type` | IANA type from the sealed payload |
| `sha256` | Hex digest of the image bytes (bytes themselves stay in `.tes`) |
| `width` / `height` | Intrinsic pixels when known |
| `provenance` | Optional opaque library / vault key for rename fan-out (THI-791) |

Emitted when the document has figures; ignored on decode (regenerated from the
`.tes` on `edit-read`, including `filename` / `provenance` when sealed).
`tes format` preserves declared attrs when open as a buffer only. Legacy
`\media{7}` / packed one-line entries still skip cleanly.

### `\block{title="…" caption="…" class="…" lang=… align=… indent=N size=N leading=N space_before=N space_after=N}`

Optional, immediately before a Markdown block, for the few `TextHeader`
attributes Markdown can't express. Prefer the multiline form (same shape as
`\tessera{…}`):

````text
\block{
  title="Listing 1"
  caption="Prints hello"
}
```rust
fn main() {}
```
````

- `title` renders **above** the block
- `caption` renders **below** the block
- Both are valid only on `table`, `math`, and `code_block` (mermaid = fenced
  code with language `mermaid` plus this directive)
- `indent=N` sets the print **band** level (`0` = content margin). Points =
  `N ×` profile step (`resume@0` uses 14pt). Orthogonal to list nesting:
  `\block{indent=2}` before a list applies to every item in that run; Markdown
  `  - nested` only bumps `list_depth`. Also attaches to a following `\row{…}`
  when the `\block` body is otherwise empty.
- `size=N` (integer PDF points, **6..=72**) is valid **only on headings**.
  Seals to `TextHeader.body_size`; print IR maps it to weave
  `Heading.body_size` so the section body (this heading through the next
  same-or-higher-level heading) lays out at that size. Absent → profile body
  size (THI-435 / **0.3.1**, weave **0.2.15**).
- `leading=N`, `space_before=N`, and `space_after=N` are valid on `heading`,
  `paragraph`, `blockquote`, `list_item`, and `callout` (THI-810 / **0.3.8**,
  expanded to non-heading blocks in **0.3.10** / THI-815; `size=` stays
  heading-only). `leading` is thousandths of the active font size
  (`1150` = 1.15, **800..=100000**; cap raised to 100 in **0.3.9** / THI-813).
  `100000` does not fit in a `u16`, so `leading_milli` is a `u32`.
  `space_before` and `space_after` are points before and after the block (or
  each block in the section on a heading; **0..=96**). Any subset may be set.
  Absent keeps the enclosing section or page-setup value. Native PDF paints
  them on weave **0.2.21**; HTML ignores them. `gap=tight` / `gap=airy` is
  unchanged.

Also accepted: `class`, `lang`, `align` (`start` / `center` / `end` / `justify`).
Print maps `align` onto weave per-block `text_align` (`start→left`, `end→right`);
omit to inherit from enclosing `\columns{align=…}` or pack `[paragraph] text_align`
(THI-398). Everything else — role, heading level,
list kind/depth, fence language, table structure — comes from Markdown. When a
`\block{}` precedes a multi-block Markdown run, attrs apply to **at least the
first** resulting block (`indent` additionally spreads across a consecutive
list-item run).

Legacy `\text{…}` is still accepted on read and rewritten to `\block{…}` on
encode / `tes format`.

### `\figure{image=N placement=… alt="…" [region="…"] [title="…"] [caption="…"] [title_align=…] [caption_align=…] [scale=…] [crop=…]}`

Attrs-only (same shape as `\attach{…}`): `image` points at a `\media{…}` /
`media:N` payload; `alt` is required. `title` renders above the image; `caption`
below (as `figcaption`). Multiline brace form is preferred on encode.

Optional display fields travel with this use of the image (THI-778 / THI-785 /
**0.3.6**). `title_align` and `caption_align` are `start`, `center`, or `end`.
`scale` is a decimal from `0.05` to `4` (`1` is the fitted size; stored as
`scale_milli`, where `1000` = 1). `crop` is `x,y,width,height` as fractions
from 0 to 1, origin at the top-left. Omit any of them and the theme default
applies. A crop of the whole image is stored as absent. Native PDF sizes and
clips the existing PNG or JPEG. HTML aligns the title and caption and records
`data-scale` / `data-crop` on the figure.

Legacy buffers with a following `![alt](media:N)` body are still accepted; the
Markdown alt/id win if present. New encodes do not emit that line.

### `\cite{[label=…] [author="…"] [title="…"] [year=…] …}`

Bibliography stub only (attrs; **no** `>` body, **no** `target_*`). Carries
`label` / BibTeX-shaped fields that seal into `CitePayload.source`. Import from
`.bib` produces these. `tes format` parks biblio stubs at the **end** of the
document.

**Inline** `\cite{key}` in prose resolves to a biblio cite chunk by `label` /
`source.cite_key`, stores `InlineKind::Citation`, and exports as `[1]` or
`[@key]` per catalog `cite_style_id`.

### `\footnote{body}` / `\endnote{body}`

Inline in prose (not body-line directives). Decode rewrites the command to a
ZWSP marker and a pending note; seal stores `InlineKind::Note { kind, body }`.
Encode restores `\footnote{…}` / `\endnote{…}`. Note body is plain text in v1
(no nested Tessprek). Native print maps to weave `TextRun.note_id` plus a
`PrintBlock::Note` def (footnote band vs end dump). HTML emits
`<sup class="footnote|endnote" title="…">`.

### `\quote{[label=…] target_doc=UUID target_chunk=N [target_byte_start=N] [target_byte_end=N] [page=N] quote="…"}`

Passage from another (or the same) `.tes` — targets + excerpt in the `quote=`
attr. Same underlying cite chunk type; Tessprek command is `\quote`, not
`\cite`.

### `\ref{[label=…] target_doc=UUID target_chunk=N …}`

Pointer to a doc/chunk **without** an excerpt (empty `quote` on the payload).

### `\slide{layout=ID regions="name:chunk_id[,name:chunk_id…]"}`

No body (metadata only, mirrors `SlidePayload`).

### `\layout{…}` (D24)

Sealed layout chunk. One op per line (or whitespace-separated). Unknown op /
bad `frac` → hard parse error.

```text
\layout{
  place frac=0.875 content="87.5%"
  vspace=small
  rule frac=1
}
```

| Op | Forms |
| --- | --- |
| `place` | `frac=0..=1` **or** `em=N`; content via `content="…"` or trailing `{…}`; `\font{id}{…}` inside content seals to spans |
| `vspace` | `vspace=small\|med\|big` or `vspace em=N` |
| `rule` | `frac=` and/or `em=` |

Semantics (flush-at-1, spacing, rejected sugar): [decisions.md — D24](decisions.md).

### `\row{pane0}{pane1}…` (THI-386)

Meta row without a table grid (LaTeX `\hfill` / `\headedsubsection` stand-in).
**At least two** consecutive content braces; brace count = pane count. Nested
`{…}` inside a pane (e.g. `\font{id}{text}`, Markdown links) is fine.

```text
\row{[Org \icon{globe}](https://example.com)}{New York, NY}
\row{*Chief Technology Officer*}{*5/2026 – Present*}
\row{Left}{Middle}{Right}
```

Seals as `TextRole::Row` + `panes` (cell-shaped: text + spans). Native PDF maps
to weave `PrintBlock::Row` (last pane natural-width flush-end; earlier panes
share leftover measure). One-row GFM tables stay tables — use `\row` for
meta/hfill layout.

### `\toc` / `\toc{…}` (THI-390)

In-document table of contents (LaTeX `\tableofcontents` stand-in). **Not** the
vault/hub TOC pane — this is sealed body content that expands at print/HTML
from heading chunks.

```text
\toc
\toc{depth=2 title="Contents"}
\toc{depth=3 page_numbers=false}
\toc{section_numbers=false}
\toc{leaders=false}
```

| Attr | Meaning |
| --- | --- |
| `depth` | Max heading level to include (1–6; default 3) |
| `title` | Optional label above the list (strong paragraph in print) |
| `page_numbers` | Page column on TOC lines (default **on**; weave resolves from heading dests). Set `false` to omit. |
| `section_numbers` | Hierarchical prefixes `1`, `1.1`, … **and band indent** for nested levels (default **on**). |
| `leaders` | Dotted leaders between title and page (default **on**). Set `false` for a plain gap. |

Seals as `TextRole::Toc` (empty body; live marker). Round-trip re-emits `\toc` /
`\toc{…}` — not a frozen Markdown list. Native PDF expands to weave
`PrintBlock::TocEntry` (clickable `h-{chunk_id}` dests); HTML expands to a nested
list of links to `#chunk-N`.

Native PDF also builds a **reader outline / bookmarks** tree from those same
heading dests (THI-393) — sidebar navigation, independent of whether `\toc`
appears in the body. See [glossary — PDF outline](glossary.md).

### `\lof` / `\lof{…}` · `\lot` / `\lot{…}` (THI-395)

In-document **list of figures** / **list of tables** (LaTeX `\listoffigures` /
`\listoftables` stand-ins). Same live-marker model as `\toc`: place anywhere in
reading order; print/HTML expand from float **titles** by default.

```text
\lof
\lof{title="List of Figures"}
\lot{title="Tables" page_numbers=false}
\lof{source=caption}
```

| Attr | Meaning |
| --- | --- |
| `title` | Optional label above the list (strong paragraph in print) |
| `page_numbers` | Page column (default **on**; weave resolves from `f-*` / `t-*` dests). Set `false` to omit. |
| `leaders` | Dotted leaders between title and page (default **on**). |
| `source` | Float field for list lines: `title` (default) or `caption`. Floats missing that field are **omitted**. |

Seals as `TextRole::Lof` / `TextRole::Lot` (empty body). Round-trip re-emits
`\lof` / `\lot` — not a frozen Markdown list. Native PDF expands to
`PrintBlock::TocEntry` with `Figure N.` / `Table N.` prefixes; HTML expands to
`<nav class="lof|lot">` ordered links to `#chunk-N`.

### `\columns` / `\columns{…}` … `\endcolumns` (THI-391)

Continuous multi-column **body flow** (newspaper / article). Distinct from
`\row` (meta hfill panes) and deck two-column slides.

```text
\columns{n=2 gap=16}
Lorem… (fills left, then right)

## Mid heading stays in the column (native)

More lorem…
\endcolumns

\columns{n=2 gap=14 align=justify}
Lorem… (children inherit justify)
\endcolumns
```

| Attr | Meaning |
| --- | --- |
| `n` | Column count (1–6; default **2**; weave clamps to 2..=6 at layout) |
| `gap` | Gap between columns in points; omit → pack `[body_columns].gap` |
| `align` | Region default for children that omit chunk align: `start` / `center` / `end` / `justify` (sealed Tessera names; print maps `start→left`, `end→right`). Omit → pack `[paragraph] text_align` |

Seals as empty-body markers `TextRole::Columns` / `TextRole::ColumnsEnd`
(`columns_count`, `columns_gap`, optional `align`). Print folds intervening
chunks into weave `PrintBlock::Columns`. Nested `\columns` soft-flushes the
previous region and starts a new one; unclosed regions flush at EOF. Native PDF
(weave **0.2.14**) keeps headings, `\box`, tables, and display math **in** the
column; figures, TOC, rows, notes, and nested columns still span. HTML emits
`<div class="tes-columns" style="columns: N; column-gap: Xpt; text-align: …">`
… `</div>` (headings still get `column-span: all` on Chromium). Per-chunk `\block{align=…}` still
overrides the region default on that chunk.

### `\box{kind=note title="…"}`

Labeled box. Attrs in braces; **one following paragraph** is the body (stops at
a blank line or the next command). Sealed as `TextRole::Callout` + `callout_kind`
+ optional `title`. Native PDF draws a left line today; a colored fill can use
the same command later.

```text
\box{kind=definition title="Trace minimale"}
Une trace minimale est une trace dont le support ne peut pas être réduit.

\box{kind=proof}
Immediate from the definition of support.

\box{kind=note title="Note"}
Do not skip this step.

\box{kind=abstract}
Full-width abstract. Keywords are `\box{kind=keywords title="Keywords"}`.
```

`kind=` is the label type (`definition`, `theorem`, `lemma`, `proof`, `note`,
`question`, `author`, `keywords`, `abstract`, …). Encode always writes `\box`.

Print maps to weave `PrintBlock::Callout` (one paint; Tessera owns the visible
label, e.g. `Definition (Trace minimale).`). HTML: `<aside class="tes-callout tes-callout-{kind}">`.
No product auto-numbering.

### `\attach{filename="…" media_type=… sha256=HEX [caption="…"]}`

No body; attachment bytes are never projected into Tessprek (inert — see
`docs/security.md`).

## Encode / decode flow

**Encode** (`encode_tessprek` / `encode_content_blocks`):

1. Write a multiline `\tessera{…}` header from [`TessprekDocMeta`] / catalog
   (`format`, `version`, `source-hash`, `doc_id`, `title`, …). Single-line
   headers remain accepted on decode.
2. Collect the reading-order chunk ids → `\ids{…}`.
3. Collect figure image payloads → `\media{…}` rows with type/hash/size plus
   optional `filename` / `provenance` (omit if none).
4. Per chunk: text → optional `\block{…}` + Markdown via
   `OrderedListNumbering` + `TextHeader::render_markdown_with_links_indexed`
   (contiguous ordered items become `1.` / `2.` / …; nested depths restart;
   consecutive list items stay tight — one `\n`, not a blank line);
   figure/cite/quote/ref/slide/layout/attachment → brace command (+ body where
   required; no `chunk=` attr on the command itself — the id lives only in
   `\ids{}`).

**Decode** (`decode_tessprek`, strict):

1. Require `\tessera{…version=2…}` as the first non-blank header block
   (one line or multiline; extra catalog keys accepted for display; not
   applied to the sealed catalog).
2. Parse `\ids{…}`; skip optional `\media{…}` (informational; regenerated
   on encode).
3. Scan the rest: brace commands vs. free Markdown runs (up to the next
   `\cmd{`).
4. Free Markdown → `parse_markdown_blocks` (plus a small pipe-table splitter
   for back-to-back tables with no blank line between, matching
   `tes import --markdown`).
5. Zip the resulting blocks with `\ids{}` in order; **error** on a count
   mismatch (message points at `:TesseraFormat` / format-on-save /
   `tes format` to refresh `\ids{}`).
6. `\block{…}` (or legacy `\text{…}`) attrs apply to the first block of the
   following free run.

`normalize_tessprek` (`tes format`) reuses the same scanner but is lenient
about the header/`\ids{}` and reallocates ids positionally (reusing declared
ids where the block count lines up, else allocating fresh ones beyond the max
declared id) — see `src/edit/tessprek/format.rs`.

## Known limitations (locked-sketch scope)

- **Native PDF cite/quote/ref blocks** are still skipped in the print IR
  builder (`ChunkType::Cite`); Chromium HTML-print shows them. Track under
  template/print dogfood ([THI-324](https://linear.app/thicclatka/issue/THI-324))
  or a small print-IR child — not a Tessprek codec gap.
- **Legacy TSV-bodied tables** (`role = table` with no structured `TableData`,
  a v0 read-compat path) round-trip through v2 as a `tsv`-tagged code fence,
  not a table — extremely rare in practice since the writer always populates
  structured `TableData` for new content.
- `normalize_tessprek` id reuse is purely **positional** against the flat
  `\ids{}` list; it does not try to track "this specific directive" through a
  reformat the way v1's inline per-block ids could. This only matters for
  hand-edited/malformed buffers fed to `tes format`, not the `edit_read` →
  `apply_ops`/`edit_write` round trip (which always uses real `.tes` chunk
  ids via strict `decode_tessprek`).
