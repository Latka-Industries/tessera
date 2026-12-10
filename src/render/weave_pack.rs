//! Pack `weave.toml` → [`ariadnes_weave::LayoutKnobs`] (D23 / THI-357), then
//! optional pack `weave.css`.
//!
//! Theme stylesheets (`themes/print.css` and other manifest `themes`) stay on
//! the HTML / Chromium path and are never passed to [`ariadnes_weave::parse_css`].
//! Native emit merges a sparse TOML overlay onto [`LayoutKnobs::bundled`], then
//! applies the weave CSS subset ([`DEFAULT_WEAVE_CSS_NAME`](super::template::DEFAULT_WEAVE_CSS_NAME)
//! or manifest `weave_css`) with [`ariadnes_weave::CssStylesheet::apply`].
//! TOML is the base. CSS is the overlay. Unsupported CSS fails with the parser
//! error. Borders and non-body backgrounds warn on stderr; they are not dropped
//! and they do not fail the export.

use std::fs;
use std::path::Path;

use ariadnes_weave::{LayoutKnobs, PrintProfileId};
use toml::Value;

use super::template::{TemplatePack, resolve_template_id};
use crate::error::{Result, TesError};

/// Prose section tables that may sit at the pack `weave.toml` root (D23 aesthetics).
const PROSE_ROOT_SECTIONS: &[&str] = &[
    "paragraph",
    "heading",
    "quote",
    "code",
    "list",
    "indent",
    "figure",
    "caption",
    "wrap",
    "text",
    "cite",
    "link",
    "body_columns",
    "body",
    "callout",
];

/// Category keys on [`LayoutKnobs`].
const LAYOUT_CATEGORIES: &[&str] = &["prose", "table", "deck", "math", "page"];

/// Resolve pack layout for native emit: bundled knobs, optionally overlaid by pack
/// `weave.toml` (manifest `weave` path or convention `weave.toml`).
///
/// Missing template pack/root yields bundled defaults (pre-D23 behavior). A present
/// pack with a bad `weave.toml` still errors.
///
/// # Errors
///
/// Returns [`TesError::InvalidTemplate`] if the overlay cannot be read or merged.
pub fn resolve_pack_layout(
    template_root: impl AsRef<Path>,
    template_id: Option<&str>,
    catalog_template_id: Option<&str>,
) -> Result<LayoutKnobs> {
    let id = resolve_template_id(template_id, catalog_template_id);
    match TemplatePack::resolve(template_root, id) {
        Ok(pack) => pack_layout_knobs(&pack),
        Err(TesError::TemplateNotFound { .. }) => Ok(LayoutKnobs::bundled()),
        Err(err) => Err(err),
    }
}

/// Layout knobs for a loaded pack (bundled baseline + optional overlay).
///
/// Sparse `weave.toml` and/or master `tessera.toml` `[weave]` (THI-367). Both is a
/// hard error.
///
/// # Errors
///
/// Returns [`TesError::InvalidTemplate`] / [`TesError::Io`] when an overlay is
/// present but invalid.
pub fn pack_layout_knobs(pack: &TemplatePack) -> Result<LayoutKnobs> {
    use crate::render::pack_master::{load_pack_master, resolve_weave_raw};

    let master = load_pack_master(pack)?;
    let Some((raw, source)) = resolve_weave_raw(pack, master.as_ref())? else {
        return Ok(LayoutKnobs::bundled());
    };
    merge_weave_toml(&raw).map_err(|message| TesError::InvalidTemplate {
        message: format!(
            "pack '{}' weave overlay ({source}): {message}",
            pack.manifest.id
        ),
    })
}

/// Apply the pack weave CSS subset onto `knobs` after TOML has been merged.
///
/// Missing pack or missing CSS file leaves `knobs` unchanged. A present file
/// that [`ariadnes_weave::parse_css`] rejects fails with that parser error.
/// Warnings (borders, non-body backgrounds) are printed to stderr.
///
/// Call this after [`resolve_pack_layout`] / [`pack_layout_knobs`] and before
/// `emit_pdf_with`. `profile` is the document print profile so lengths that
/// depend on body size resolve against the same metrics emit starts from.
///
/// # Errors
///
/// Returns [`TesError::InvalidTemplate`] when the CSS file cannot be read or
/// parsed, or [`TesError::PdfEngine`] when `profile` cannot be resolved.
pub fn apply_pack_weave_css(
    template_root: impl AsRef<Path>,
    template_id: Option<&str>,
    catalog_template_id: Option<&str>,
    profile: &PrintProfileId,
    knobs: &mut LayoutKnobs,
) -> Result<()> {
    let id = resolve_template_id(template_id, catalog_template_id);
    let pack = match TemplatePack::resolve(template_root, id) {
        Ok(pack) => pack,
        Err(TesError::TemplateNotFound { .. }) => return Ok(()),
        Err(err) => return Err(err),
    };
    let Some(path) = pack.weave_css_path() else {
        return Ok(());
    };
    let raw = fs::read_to_string(&path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            TesError::InvalidTemplate {
                message: format!(
                    "pack '{}' weave CSS missing: {}",
                    pack.manifest.id,
                    path.display()
                ),
            }
        } else {
            TesError::Io(err)
        }
    })?;
    let mut sheet = ariadnes_weave::parse_css(&raw).map_err(|err| TesError::InvalidTemplate {
        message: format!(
            "pack '{}' weave CSS ({}): {err}",
            pack.manifest.id,
            path.display()
        ),
    })?;
    let mut metrics =
        ariadnes_weave::resolve_metrics(profile).map_err(|err| TesError::PdfEngine {
            message: format!("ariadnes-weave profile: {err}"),
        })?;
    sheet.apply(&mut metrics, knobs);
    for warning in &sheet.warnings {
        eprintln!(
            "pack '{}' weave CSS:{}:{}: {}",
            pack.manifest.id, warning.line, warning.column, warning.message
        );
    }
    Ok(())
}

/// Merge sparse pack TOML onto [`LayoutKnobs::bundled`].
///
/// Accepts category-rooted tables (`[prose.quote]`, `[page.footer]`, …) and
/// convenience prose sections at the root (`[figure]`, `[caption]`, `[quote]`, …).
///
/// # Errors
///
/// Returns a human-readable parse/merge error string.
pub fn merge_weave_toml(raw: &str) -> std::result::Result<LayoutKnobs, String> {
    let overlay: Value = toml::from_str(raw).map_err(|e| format!("TOML parse error: {e}"))?;
    let overlay = normalize_pack_overlay(overlay)?;
    let mut base = Value::try_from(LayoutKnobs::bundled())
        .map_err(|e| format!("serialize bundled knobs: {e}"))?;
    merge_toml_value(&mut base, &overlay);
    base.try_into()
        .map_err(|e| format!("merged knobs invalid: {e}"))
}

fn normalize_pack_overlay(overlay: Value) -> std::result::Result<Value, String> {
    let Value::Table(mut root) = overlay else {
        return Err("weave.toml root must be a table".into());
    };

    let mut prose_convenience = toml::map::Map::new();
    let mut unknown = Vec::new();
    for key in root.keys().cloned().collect::<Vec<_>>() {
        if LAYOUT_CATEGORIES.contains(&key.as_str()) {
            continue;
        }
        if PROSE_ROOT_SECTIONS.contains(&key.as_str()) {
            if let Some(val) = root.remove(&key) {
                prose_convenience.insert(key, val);
            }
        } else {
            unknown.push(key);
        }
    }
    if !unknown.is_empty() {
        unknown.sort();
        return Err(format!(
            "unknown top-level key(s): {} (use prose/table/deck/math/page, or prose sections {})",
            unknown.join(", "),
            PROSE_ROOT_SECTIONS.join("/")
        ));
    }
    if !prose_convenience.is_empty() {
        let prose_overlay = Value::Table(prose_convenience);
        match root.get_mut("prose") {
            Some(prose @ Value::Table(_)) => merge_toml_value(prose, &prose_overlay),
            Some(_) => return Err("[prose] must be a table".into()),
            None => {
                root.insert("prose".into(), prose_overlay);
            }
        }
    }
    Ok(Value::Table(root))
}

fn merge_toml_value(base: &mut Value, overlay: &Value) {
    match (base, overlay) {
        (Value::Table(base_table), Value::Table(over_table)) => {
            for (key, value) in over_table {
                match base_table.get_mut(key) {
                    Some(existing) => merge_toml_value(existing, value),
                    None => {
                        base_table.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        (base, overlay) => *base = overlay.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use std::path::PathBuf;

    use ariadnes_weave::EmitOptions;

    #[test]
    fn sparse_quote_root_merges_onto_bundled() {
        let knobs = merge_weave_toml(
            r##"
[quote]
indent = 40.0
italic = false
color = "#445566"

[text]
color = "#112233"

[cite]
underline = true
"##,
        )
        .unwrap();
        assert!((knobs.prose.quote.indent - 40.0).abs() < f32::EPSILON);
        assert!(!knobs.prose.quote.italic);
        assert_eq!(knobs.prose.quote.color.unwrap().to_hex_string(), "#445566");
        assert_eq!(knobs.prose.text.color.unwrap().to_hex_string(), "#112233");
        assert!(knobs.prose.cite.underline);
        // Untouched keys keep bundled defaults.
        assert!((knobs.prose.paragraph.gap_after - 10.0).abs() < f32::EPSILON);
    }

    #[test]
    fn category_font_pins_merge_onto_bundled() {
        let knobs = merge_weave_toml(
            r#"
[heading]
font = "display"

[text]
font = "body"

[quote]
font = "armenian"

[cite]
font = "body"
"#,
        )
        .unwrap();
        assert_eq!(knobs.prose.heading.font.as_deref(), Some("display"));
        assert_eq!(knobs.prose.text.font.as_deref(), Some("body"));
        assert_eq!(knobs.prose.quote.font.as_deref(), Some("armenian"));
        assert_eq!(knobs.prose.cite.font.as_deref(), Some("body"));
        // Spacing defaults untouched.
        assert!((knobs.prose.heading.gap_after - 8.0).abs() < f32::EPSILON);
    }

    #[test]
    fn category_rooted_overlay() {
        let knobs = merge_weave_toml(
            r#"
[prose.quote]
indent = 22.0

[page.footer]
font_size = 11.0
format = "p.{page}"
align = "right"

[page.header]
enabled = true
format = "{title}"
"#,
        )
        .unwrap();
        assert!((knobs.prose.quote.indent - 22.0).abs() < f32::EPSILON);
        assert!((knobs.page.footer.font_size - 11.0).abs() < f32::EPSILON);
        assert_eq!(knobs.page.footer.format, "p.{page}");
        assert_eq!(knobs.page.footer.align, ariadnes_weave::ChromeAlign::Right);
        assert!(knobs.page.header.enabled);
        assert_eq!(knobs.page.header.format, "{title}");
    }

    #[test]
    fn wrap_and_indent_root_sections_merge() {
        let knobs = merge_weave_toml(
            r#"
[indent]
step = 48.0

[wrap]
hyphenate = false
orphan_lines = 3
widow_lines = 3
"#,
        )
        .unwrap();
        assert!((knobs.prose.indent.step - 48.0).abs() < f32::EPSILON);
        assert!(!knobs.prose.wrap.hyphenate);
        assert_eq!(knobs.prose.wrap.orphan_lines, 3);
        assert_eq!(knobs.prose.wrap.widow_lines, 3);
    }

    #[test]
    fn figure_and_caption_root_sections_merge() {
        let knobs = merge_weave_toml(
            r#"
[figure]
align = "right"
max_width_factor = 0.55

[caption]
text_align = "justify"
"#,
        )
        .unwrap();
        assert_eq!(knobs.prose.figure.align, ariadnes_weave::FigureAlign::Right);
        assert!((knobs.prose.figure.max_width_factor - 0.55).abs() < f32::EPSILON);
        assert_eq!(
            knobs.prose.caption.text_align,
            ariadnes_weave::FigureTextAlign::Justify
        );
    }

    #[test]
    fn body_line_numbers_and_page_roman_merge() {
        let knobs = merge_weave_toml(
            r#"
[body]
line_numbers = true

[page.numbers]
style = "roman"

[page.header]
align_even = "right"
format_even = "{title}"
"#,
        )
        .unwrap();
        assert!(knobs.prose.body.numbers);
        assert_eq!(
            knobs.page.numbers.style,
            ariadnes_weave::PageNumberStyle::Roman
        );
        assert_eq!(
            knobs.page.header.align_even,
            Some(ariadnes_weave::ChromeAlign::Right)
        );
        assert_eq!(knobs.page.header.format_even.as_deref(), Some("{title}"));
    }

    #[test]
    fn rejects_unknown_top_level_key() {
        let err = merge_weave_toml("[fonts]\nfoo = 1\n").unwrap_err();
        assert!(err.contains("unknown top-level key"));
    }

    #[test]
    fn minimal_pack_weave_changes_emit_options() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("templates/minimal");
        let pack = TemplatePack::load(&root).unwrap();
        let layout = pack_layout_knobs(&pack).unwrap();
        assert!((layout.prose.quote.indent - 28.0).abs() < f32::EPSILON);
        assert_eq!(layout.prose.heading.font.as_deref(), Some("test"));
        let opts = EmitOptions::bundled_only().with_layout(layout);
        assert!((opts.layout.prose.quote.indent - 28.0).abs() < f32::EPSILON);
        assert_eq!(opts.layout.prose.heading.font.as_deref(), Some("test"));
    }

    #[test]
    fn master_pack_fixture_weave_matches_minimal() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("templates/master_pack");
        let pack = TemplatePack::load(&root).unwrap();
        let layout = pack_layout_knobs(&pack).unwrap();
        assert!((layout.prose.quote.indent - 28.0).abs() < f32::EPSILON);
        assert_eq!(layout.prose.heading.font.as_deref(), Some("test"));
    }

    #[test]
    fn missing_pack_keeps_bundled() {
        let knobs = resolve_pack_layout("/no/such/templates", None, None).unwrap();
        assert_eq!(knobs, LayoutKnobs::bundled());
    }

    #[test]
    fn missing_convention_file_keeps_bundled() {
        let dir = tempfile::tempdir().unwrap();
        let mut file = fs::File::create(dir.path().join("manifest.json")).unwrap();
        write!(
            file,
            r#"{{"id":"bare","version":"0.0.1","themes":{{"draft":"draft.css"}}}}"#
        )
        .unwrap();
        fs::write(dir.path().join("draft.css"), "body{}").unwrap();
        let pack = TemplatePack::load(dir.path()).unwrap();
        assert_eq!(pack_layout_knobs(&pack).unwrap(), LayoutKnobs::bundled());
    }

    #[test]
    fn page_setup_new_keys_merge_onto_bundled() {
        let knobs = merge_weave_toml(
            r#"
[page.setup]
margin_top = 40.0
margin_bottom = 50.0
margin_left = 36.0
page_size = "letter"
footer_inset = 28.0
page_number_format = "page_n"
page_number_align = "start"
"#,
        )
        .unwrap();
        let setup = &knobs.page.setup;
        assert!((setup.margin_top.unwrap() - 40.0).abs() < f32::EPSILON);
        assert!((setup.margin_bottom.unwrap() - 50.0).abs() < f32::EPSILON);
        assert!((setup.margin_left.unwrap() - 36.0).abs() < f32::EPSILON);
        assert!(setup.margin.is_none());
        assert!(setup.margin_right.is_none());
        assert!(setup.body_pt.is_none());
        assert_eq!(setup.page_size, Some(ariadnes_weave::PageSize::UsLetter));
        assert!((setup.footer_inset.unwrap() - 28.0).abs() < f32::EPSILON);
        assert_eq!(
            setup.page_number_format,
            Some(ariadnes_weave::PageNumberFormat::PageN)
        );
        assert_eq!(
            setup.page_number_align,
            Some(ariadnes_weave::PageNumberAlign::Left)
        );
        assert!((knobs.prose.paragraph.gap_after - 10.0).abs() < f32::EPSILON);
    }

    #[test]
    fn page_number_align_end_and_hidden_format() {
        let knobs = merge_weave_toml(
            r#"
[page.setup]
page_number_align = "end"
page_number_format = "dash"
"#,
        )
        .unwrap();
        assert_eq!(
            knobs.page.setup.page_number_align,
            Some(ariadnes_weave::PageNumberAlign::Right)
        );
        assert_eq!(
            knobs.page.setup.page_number_format,
            Some(ariadnes_weave::PageNumberFormat::Dash)
        );
    }

    #[test]
    fn master_page_setup_merges() {
        let dir = tempfile::tempdir().unwrap();
        let mut file = fs::File::create(dir.path().join("manifest.json")).unwrap();
        write!(
            file,
            r#"{{"id":"master","version":"0.0.1","themes":{{"print":"themes/print.css"}}}}"#
        )
        .unwrap();
        fs::create_dir_all(dir.path().join("themes")).unwrap();
        fs::write(
            dir.path().join("themes/print.css"),
            "body { display: flex; }\n",
        )
        .unwrap();
        fs::write(
            dir.path().join("tessera.toml"),
            r#"
[weave.page.setup]
page_size = "widescreen-16x9"
margin_right = 40.0
page_number_align = "end"
page_number_format = "number"
"#,
        )
        .unwrap();
        let pack = TemplatePack::load(dir.path()).unwrap();
        let knobs = pack_layout_knobs(&pack).unwrap();
        assert_eq!(
            knobs.page.setup.page_size,
            Some(ariadnes_weave::PageSize::Widescreen16x9)
        );
        assert!((knobs.page.setup.margin_right.unwrap() - 40.0).abs() < f32::EPSILON);
        assert!(knobs.page.setup.margin_left.is_none());
        assert_eq!(
            knobs.page.setup.page_number_align,
            Some(ariadnes_weave::PageNumberAlign::Right)
        );
        assert_eq!(
            knobs.page.setup.page_number_format,
            Some(ariadnes_weave::PageNumberFormat::Number)
        );
    }

    #[test]
    fn weave_css_overlays_toml_and_keeps_unmentioned_setup() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("css");
        fs::create_dir_all(&dir).unwrap();
        let mut file = fs::File::create(dir.join("manifest.json")).unwrap();
        write!(
            file,
            r#"{{"id":"css","version":"0.0.1","themes":{{"print":"themes/print.css"}}}}"#
        )
        .unwrap();
        fs::create_dir_all(dir.join("themes")).unwrap();
        fs::write(dir.join("themes/print.css"), "body { display: flex; }\n").unwrap();
        fs::write(
            dir.join("weave.toml"),
            r#"
[page.setup]
page_size = "letter"
margin_left = 90.0
page_number_format = "page_n"
page_number_align = "right"
"#,
        )
        .unwrap();
        fs::write(
            dir.join("weave.css"),
            "@page { size: a4; margin-right: 48pt; }\n",
        )
        .unwrap();
        let pack = TemplatePack::load(&dir).unwrap();
        let mut knobs = pack_layout_knobs(&pack).unwrap();
        apply_pack_weave_css(
            root.path(),
            Some("css"),
            None,
            &ariadnes_weave::PrintProfileId::print_v0(),
            &mut knobs,
        )
        .unwrap();
        assert_eq!(
            knobs.page.setup.page_size,
            Some(ariadnes_weave::PageSize::A4)
        );
        assert!((knobs.page.setup.margin_left.unwrap() - 90.0).abs() < f32::EPSILON);
        assert!((knobs.page.setup.margin_right.unwrap() - 48.0).abs() < f32::EPSILON);
        assert_eq!(
            knobs.page.setup.page_number_format,
            Some(ariadnes_weave::PageNumberFormat::PageN)
        );
        assert_eq!(
            knobs.page.setup.page_number_align,
            Some(ariadnes_weave::PageNumberAlign::Right)
        );
    }

    #[test]
    fn weave_css_parser_error_is_returned() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("badcss");
        fs::create_dir_all(&dir).unwrap();
        let mut file = fs::File::create(dir.join("manifest.json")).unwrap();
        write!(
            file,
            r#"{{"id":"badcss","version":"0.0.1","themes":{{"draft":"draft.css"}}}}"#
        )
        .unwrap();
        fs::write(dir.join("draft.css"), "body { display: flex; }\n").unwrap();
        fs::write(dir.join("weave.css"), "body { display: flex; }\n").unwrap();
        let mut knobs = LayoutKnobs::bundled();
        let err = apply_pack_weave_css(
            root.path(),
            Some("badcss"),
            None,
            &ariadnes_weave::PrintProfileId::print_v0(),
            &mut knobs,
        )
        .unwrap_err();
        let message = err.to_string();
        assert!(message.contains("CSS parse error"), "{message}");
        assert!(message.contains("display"), "{message}");
    }

    #[test]
    fn theme_print_css_is_not_parsed_as_weave_css() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("themeonly");
        fs::create_dir_all(dir.join("themes")).unwrap();
        let mut file = fs::File::create(dir.join("manifest.json")).unwrap();
        write!(
            file,
            r#"{{"id":"themeonly","version":"0.0.1","themes":{{"print":"themes/print.css"}}}}"#
        )
        .unwrap();
        fs::write(dir.join("themes/print.css"), "body { display: flex; }\n").unwrap();
        let mut knobs = LayoutKnobs::bundled();
        let before = knobs.clone();
        apply_pack_weave_css(
            root.path(),
            Some("themeonly"),
            None,
            &ariadnes_weave::PrintProfileId::print_v0(),
            &mut knobs,
        )
        .unwrap();
        assert_eq!(knobs, before);
    }
}
