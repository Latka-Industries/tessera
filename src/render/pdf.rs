//! Print/PDF export under [`crate::render`].
//!
//! Two backends:
//! - **Native** (THI-294 / THI-350, feature `native-pdf`): print IR →
//!   `ariadnes_weave::emit_pdf_with` with pack overlays (D23): `weave.toml` →
//!   layout knobs (THI-357), optional `weave.css` subset on top of those knobs,
//!   `fonts.toml` → `EmitOptions::pinned_faces` (THI-356).
//!   CLI / library default since 0.3.0. Theme `themes/print.css` is not an input.
//! - **Chromium** (opt-in `--backend chromium`): semantic HTML + print-theme →
//!   headless Chromium
//!
//! Browser preview (`tes serve --theme print`) still shares the HTML path with
//! the Chromium backend. PDF is never an editable canonical source.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use super::template::{ThemeFallback, resolve_pack_and_theme};
use crate::catalog::file::TesFile;
use crate::error::{Result, TesError};
use crate::io::export::{ExportOptions, ExportView, export_file};
use crate::layout::DocKind;

/// PDF generation engine for [`export_pdf`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfBackend {
    /// HTML + print theme → headless Chromium (`--backend chromium` since 0.3.0).
    Chromium,
    /// Print IR → ariadnes-weave (CLI / library default since 0.3.0).
    Native,
}

impl Default for PdfBackend {
    fn default() -> Self {
        if cfg!(feature = "native-pdf") {
            Self::Native
        } else {
            Self::Chromium
        }
    }
}

impl PdfBackend {
    /// Stable CLI / docs name (`chromium` | `native`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Chromium => "chromium",
            Self::Native => "native",
        }
    }
}

impl FromStr for PdfBackend {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "chromium" | "chrome" => Ok(Self::Chromium),
            "native" | "weave" | "ariadnes-weave" => Ok(Self::Native),
            other => Err(format!(
                "unknown PDF backend '{other}' (expected chromium|native)"
            )),
        }
    }
}

/// Optional hex color overlay applied to native PDF output after pack layout.
///
/// Used by Export Center theme modes without mutating the vault pack.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PdfColorOverlay {
    /// Page background fill (`#RGB` / `#RRGGBB`) → `page.chrome.background`.
    pub background: Option<String>,
    /// Body / math / chrome text color (`#RGB` / `#RRGGBB`) → `prose.text.color`.
    pub text: Option<String>,
    /// Heading and cite/link accent color (`#RGB` / `#RRGGBB`) → `prose.heading.color` and `prose.cite.color`.
    pub accent: Option<String>,
}

/// Options for themed HTML and PDF export.
#[derive(Debug, Clone)]
pub struct PdfExportOptions {
    /// Directory containing template pack folders.
    pub template_root: PathBuf,
    /// Pack id; falls back to catalog `template_id`, then [`super::template::DEFAULT_TEMPLATE_ID`].
    ///
    /// Used by Chromium (theme CSS) and native (optional `weave.toml` / `weave.css`).
    pub template_id: Option<String>,
    /// Theme id; defaults to [`THEME_PRINT`], or manuscript theme for `doc_kind = manuscript`.
    pub theme_id: Option<String>,
    /// Restrict PDF body to the Nth chapter (1-based H1 slice).
    pub chapter: Option<u32>,
    /// Explicit Chromium/Chrome binary; otherwise auto-detect.
    pub chrome_path: Option<PathBuf>,
    /// PDF engine; defaults to [`PdfBackend::default`] (`native` with `native-pdf`).
    pub backend: PdfBackend,
    /// Optional color overlay applied on the native path after pack `weave.toml` / `weave.css`.
    ///
    /// Leaving this `None` preserves the default Paper output.
    pub color_overlay: Option<PdfColorOverlay>,
}

impl Default for PdfExportOptions {
    fn default() -> Self {
        Self {
            template_root: PathBuf::from("templates"),
            template_id: None,
            // None → PreferPrint / PreferManuscript from doc_kind.
            theme_id: None,
            chapter: None,
            chrome_path: None,
            backend: PdfBackend::default(),
            color_overlay: None,
        }
    }
}

/// Render standalone HTML with the selected template theme CSS embedded.
///
/// Images are inlined as data URIs so the document is self-contained for print.
///
/// # Errors
///
/// Returns open/parse errors from [`TesFile::open`], template resolution errors
/// from [`super::template::TemplatePack::resolve`], or HTML export errors from
/// [`crate::io::export::export_file`].
pub fn render_themed_html(path: impl AsRef<Path>, options: &PdfExportOptions) -> Result<String> {
    let path = path.as_ref();
    let file = TesFile::open(path)?;
    let catalog = file.catalog();
    let fallback = if file.superblock().doc_kind == DocKind::Manuscript {
        ThemeFallback::PreferManuscript
    } else {
        ThemeFallback::PreferPrint
    };
    let resolved = resolve_pack_and_theme(
        catalog.and_then(|c| c.template_id.as_deref()),
        catalog.and_then(|c| c.theme_id.as_deref()),
        &options.template_root,
        options.template_id.as_deref(),
        options.theme_id.as_deref(),
        fallback,
    )?;
    let css = resolved.pack.theme_css(&resolved.theme_id)?;

    export_file(
        &file,
        ExportView::Html,
        &ExportOptions {
            chapter: options.chapter,
            standalone: true,
            embedded_css: Some(css),
            media_url_prefix: None, // data URIs for self-contained print
            ..ExportOptions::default()
        },
    )
}

/// Export `path` to a PDF file at `output`.
///
/// Backend is selected by [`PdfExportOptions::backend`] (`native` default since
/// 0.3.0 when `native-pdf` is enabled; `--backend chromium` remains opt-in).
///
/// # Errors
///
/// Returns errors from [`render_themed_html`] / [`find_chrome`] / native emit,
/// [`TesError::Io`] for output writes, or [`TesError::PdfEngine`] if emit fails,
/// the `native-pdf` feature is disabled, or output is not a PDF.
pub fn export_pdf(
    path: impl AsRef<Path>,
    output: impl AsRef<Path>,
    options: &PdfExportOptions,
) -> Result<()> {
    match options.backend {
        PdfBackend::Chromium => export_pdf_chromium(path.as_ref(), output.as_ref(), options),
        PdfBackend::Native => export_pdf_native(path.as_ref(), output.as_ref(), options),
    }
}

#[cfg(feature = "native-pdf")]
fn export_pdf_native(path: &Path, output: &Path, options: &PdfExportOptions) -> Result<()> {
    use ariadnes_weave::{EmitOptions, PrintProfileId};

    use super::pack_fonts::resolve_pack_fonts;
    use super::print::{PrintBuildOptions, build_print_document};
    use super::weave_pack::{apply_pack_weave_css, resolve_pack_layout};

    let file = TesFile::open(path)?;
    let catalog = file.catalog();
    let profile = match options.theme_id.as_deref() {
        Some("manuscript") => Some(PrintProfileId::manuscript_v0()),
        Some("deck") => Some(PrintProfileId::deck_v0()),
        Some("print") => Some(PrintProfileId::print_v0()),
        Some("print-letter") => Some(PrintProfileId::print_letter_v0()),
        Some("resume") => Some(PrintProfileId::resume_v0()),
        _ => None,
    };
    let doc = build_print_document(
        &file,
        &PrintBuildOptions {
            chapter: options.chapter,
            profile,
        },
    )?;
    let catalog_template = catalog.and_then(|c| c.template_id.as_deref());
    let mut layout = resolve_pack_layout(
        &options.template_root,
        options.template_id.as_deref(),
        catalog_template,
    )?;
    apply_pack_weave_css(
        &options.template_root,
        options.template_id.as_deref(),
        catalog_template,
        &doc.profile,
        &mut layout,
    )?;
    if let Some(overlay) = &options.color_overlay {
        apply_color_overlay(&mut layout, overlay)?;
    }
    let fonts = resolve_pack_fonts(
        &options.template_root,
        options.template_id.as_deref(),
        catalog_template,
    )?;
    let mut opts = EmitOptions::bundled_only().with_layout(layout);
    for (id, bytes) in fonts {
        // Weave API still uses pinned_faces / TextRun.face.
        opts = opts.with_pinned_face(id, bytes);
    }
    let bytes = ariadnes_weave::emit_pdf_with(&doc, &opts).map_err(|err| TesError::PdfEngine {
        message: format!("ariadnes-weave emit failed: {err}"),
    })?;
    if bytes.len() < 5 || &bytes[..5] != b"%PDF-" {
        return Err(TesError::PdfEngine {
            message: "ariadnes-weave output is not a PDF".into(),
        });
    }
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, bytes)?;
    Ok(())
}

#[cfg(feature = "native-pdf")]
fn parse_overlay_color(field: &str, raw: &str) -> Result<ariadnes_weave::HexColor> {
    ariadnes_weave::HexColor::parse(raw).map_err(|err| TesError::PdfEngine {
        message: format!("invalid PDF color overlay `{field}` ({raw:?}): {err}"),
    })
}

#[cfg(feature = "native-pdf")]
fn apply_color_overlay(
    layout: &mut ariadnes_weave::LayoutKnobs,
    overlay: &PdfColorOverlay,
) -> Result<()> {
    if let Some(bg) = &overlay.background {
        layout.page.chrome.background = Some(parse_overlay_color("background", bg)?);
    }
    if let Some(text) = &overlay.text {
        layout.prose.text.color = Some(parse_overlay_color("text", text)?);
    }
    if let Some(accent) = &overlay.accent {
        let color = parse_overlay_color("accent", accent)?;
        layout.prose.heading.color = Some(color);
        layout.prose.cite.color = Some(color);
    }
    Ok(())
}

#[cfg(not(feature = "native-pdf"))]
fn export_pdf_native(_path: &Path, _output: &Path, _options: &PdfExportOptions) -> Result<()> {
    Err(TesError::PdfEngine {
        message: "native PDF backend requires the `native-pdf` Cargo feature \
                  (default; rebuild with --features native-pdf)"
            .into(),
    })
}

fn export_pdf_chromium(path: &Path, output: &Path, options: &PdfExportOptions) -> Result<()> {
    let html = render_themed_html(path, options)?;
    let chrome = match &options.chrome_path {
        Some(p) => p.clone(),
        None => find_chrome()?,
    };

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp_dir = std::env::temp_dir().join(format!("tessera-pdf-{stamp}"));
    fs::create_dir_all(&tmp_dir)?;
    let html_path = tmp_dir.join("document.html");
    let pdf_tmp = tmp_dir.join("document.pdf");
    fs::write(&html_path, html.as_bytes())?;

    let html_url = path_to_file_url(&html_path);
    let mut cmd = Command::new(&chrome);
    cmd.arg("--headless=new")
        .arg("--disable-gpu")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-extensions")
        .arg("--disable-background-networking")
        // Small /dev/shm in CI/containers otherwise OOMs the renderer.
        .arg("--disable-dev-shm-usage")
        .arg("--no-pdf-header-footer")
        .arg(format!("--print-to-pdf={}", pdf_tmp.display()));
    // Ubuntu 23.10+ / many CI images disable unprivileged user namespaces, so
    // Chromium's sandbox aborts. Input is our own temp HTML — safe to relax.
    if chrome_needs_relaxed_sandbox() {
        cmd.arg("--no-sandbox").arg("--disable-setuid-sandbox");
    }
    let status = cmd
        .arg(&html_url)
        .status()
        .map_err(|err| TesError::PdfEngine {
            message: format!("failed to launch '{}': {err}", chrome.display()),
        })?;

    if !status.success() {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(TesError::PdfEngine {
            message: format!(
                "chrome print failed with status {status} (binary: {})",
                chrome.display()
            ),
        });
    }

    if !pdf_tmp.is_file() {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(TesError::PdfEngine {
            message: "chrome reported success but produced no PDF".into(),
        });
    }

    let bytes = fs::read(&pdf_tmp)?;
    if bytes.len() < 5 || &bytes[..5] != b"%PDF-" {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(TesError::PdfEngine {
            message: "chrome output is not a PDF".into(),
        });
    }

    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, bytes)?;
    let _ = fs::remove_dir_all(&tmp_dir);
    Ok(())
}

fn chrome_needs_relaxed_sandbox() -> bool {
    cfg!(target_os = "linux")
        || std::env::var_os("CI").is_some()
        || std::env::var_os("TES_CHROME_NO_SANDBOX").is_some()
}

/// Locate a Chromium-family browser suitable for headless print.
///
/// # Errors
///
/// Returns [`TesError::PdfEngine`] if `TES_CHROME` points to a missing binary,
/// or if no Chromium/Chrome candidate is found on `PATH` / common install paths.
pub fn find_chrome() -> Result<PathBuf> {
    if let Ok(explicit) = std::env::var("TES_CHROME") {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Ok(path);
        }
        return Err(TesError::PdfEngine {
            message: format!("TES_CHROME points to missing binary: {}", path.display()),
        });
    }

    let candidates = [
        "chromium",
        "chromium-browser",
        "google-chrome",
        "google-chrome-stable",
        "chrome",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/usr/bin/google-chrome",
        "/usr/bin/google-chrome-stable",
    ];

    for candidate in candidates {
        let path = PathBuf::from(candidate);
        if path.is_file() {
            return Ok(path);
        }
        if let Ok(output) = Command::new("which").arg(candidate).output()
            && output.status.success()
        {
            let found = String::from_utf8_lossy(&output.stdout).trim().to_owned();
            if !found.is_empty() {
                let found_path = PathBuf::from(found);
                if found_path.is_file() {
                    return Ok(found_path);
                }
            }
        }
    }

    Err(TesError::PdfEngine {
        message: "no Chromium/Chrome binary found; install Chrome or set TES_CHROME".into(),
    })
}

fn path_to_file_url(path: &Path) -> String {
    let abs = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = abs.to_string_lossy().replace('\\', "/");
    let mut url = String::from("file://");
    // Windows paths become file:///C:/…; Unix paths become file:///…
    if !raw.starts_with('/') {
        url.push('/');
    }
    for byte in raw.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => {
                url.push(*byte as char);
            }
            b => {
                let _ = write!(url, "%{b:02X}");
            }
        }
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{DocumentCatalog, TesWriterSession, TextHeader};
    use crate::layout::DocKind;
    use tempfile::tempdir;

    fn sample_doc(dir: &Path) -> PathBuf {
        let path = dir.join("print.tes");
        let mut session = TesWriterSession::create(&path, DocKind::Document);
        session
            .set_catalog(DocumentCatalog::new(
                "880e8400-e29b-41d4-a716-446655440003",
                "Print specimen",
                "2026-07-25T00:00:00Z",
                "2026-07-25T00:00:00Z",
                DocKind::Document,
            ))
            .unwrap();
        session
            .add_text_chunk(&TextHeader::heading(1), "Print specimen")
            .unwrap();
        session
            .add_text_chunk(
                &TextHeader::paragraph(),
                "This document exercises the shared HTML + print theme path.",
            )
            .unwrap();
        session.commit().unwrap();
        path
    }

    #[test]
    fn themed_html_embeds_print_css() {
        let dir = tempdir().unwrap();
        let tes = sample_doc(dir.path());
        let templates = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("templates");
        let html = render_themed_html(
            &tes,
            &PdfExportOptions {
                template_root: templates,
                theme_id: Some("print".into()),
                ..PdfExportOptions::default()
            },
        )
        .unwrap();
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(html.contains("@page"));
        assert!(html.contains("Print specimen"));
        assert!(html.contains("<style>"));
        assert!(!html.contains("/theme.css"));
    }

    #[test]
    fn manuscript_theme_and_chapter_scope() {
        let dir = tempdir().unwrap();
        let tes = dir.path().join("ms.tes");
        fs::write(&tes, crate::fixtures::samples::encode_manuscript_chapters()).unwrap();
        let templates = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("templates");
        let html = render_themed_html(
            &tes,
            &PdfExportOptions {
                template_root: templates,
                chapter: Some(2),
                // catalog theme_id is manuscript; PreferManuscript also applies.
                ..PdfExportOptions::default()
            },
        )
        .unwrap();
        assert!(html.contains("Courier"));
        assert!(html.contains("line-height: 2"));
        assert!(html.contains("Chapter 2"));
        assert!(html.contains("lantern blinked"));
        assert!(!html.contains("Chapter 1"));
        assert!(!html.contains("Chapter 3"));
        assert!(!html.contains("beta readers"));
    }

    #[cfg(feature = "native-pdf")]
    #[test]
    fn export_pdf_default_backend_is_native() {
        assert_eq!(PdfBackend::default(), PdfBackend::Native);
        assert_eq!(PdfExportOptions::default().backend, PdfBackend::Native);

        let dir = tempdir().unwrap();
        let tes = dir.path().join("note.tes");
        fs::write(&tes, crate::fixtures::v0::encode_note_three_chunks()).unwrap();
        let out = dir.path().join("default.pdf");
        export_pdf(&tes, &out, &PdfExportOptions::default()).unwrap();
        let bytes = fs::read(&out).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.len() > 200);
    }

    #[cfg(feature = "native-pdf")]
    #[test]
    fn export_pdf_native_note_three_chunks() {
        let dir = tempdir().unwrap();
        let tes = dir.path().join("note.tes");
        fs::write(&tes, crate::fixtures::v0::encode_note_three_chunks()).unwrap();
        let out = dir.path().join("native.pdf");
        export_pdf(
            &tes,
            &out,
            &PdfExportOptions {
                backend: PdfBackend::Native,
                ..PdfExportOptions::default()
            },
        )
        .unwrap();
        let bytes = fs::read(&out).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.len() > 200);
    }

    #[cfg(feature = "native-pdf")]
    #[test]
    fn export_pdf_native_honors_pack_weave_toml() {
        let dir = tempdir().unwrap();
        let tes = dir.path().join("note.tes");
        fs::write(&tes, crate::fixtures::v0::encode_note_three_chunks()).unwrap();
        let out = dir.path().join("native-pack.pdf");
        let templates = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("templates");
        export_pdf(
            &tes,
            &out,
            &PdfExportOptions {
                backend: PdfBackend::Native,
                template_root: templates,
                template_id: Some("minimal".into()),
                ..PdfExportOptions::default()
            },
        )
        .unwrap();
        let bytes = fs::read(&out).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.len() > 200);
        // Overlay load is covered in weave_pack tests; this asserts the CLI path
        // resolves the pack without erroring.
    }

    #[cfg(feature = "native-pdf")]
    #[test]
    fn export_pdf_native_category_heading_font_from_pack() {
        use crate::render::template::TemplatePack;
        use crate::render::weave_pack::pack_layout_knobs;

        let dir = tempdir().unwrap();
        let tes = dir.path().join("note.tes");
        fs::write(&tes, crate::fixtures::v0::encode_note_three_chunks()).unwrap();
        let out = dir.path().join("native-category-font.pdf");
        let templates = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("templates");
        export_pdf(
            &tes,
            &out,
            &PdfExportOptions {
                backend: PdfBackend::Native,
                template_root: templates.clone(),
                template_id: Some("minimal".into()),
                ..PdfExportOptions::default()
            },
        )
        .unwrap();
        let bytes = fs::read(&out).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        // Heading "Agenda" uses [heading] font = "test" from minimal weave.toml
        // without Tessprek \font wraps → pinned resource /P…
        assert!(
            bytes.windows(2).any(|w| w == b"/P"),
            "category heading font should embed pack pin"
        );
        let pack = TemplatePack::resolve(&templates, "minimal").unwrap();
        let layout = pack_layout_knobs(&pack).unwrap();
        assert_eq!(layout.prose.heading.font.as_deref(), Some("test"));
    }

    #[cfg(feature = "native-pdf")]
    #[test]
    fn export_pdf_native_manuscript_chapter() {
        let dir = tempdir().unwrap();
        let tes = dir.path().join("ms.tes");
        fs::write(&tes, crate::fixtures::samples::encode_manuscript_chapters()).unwrap();
        let out = dir.path().join("ch2.pdf");
        export_pdf(
            &tes,
            &out,
            &PdfExportOptions {
                backend: PdfBackend::Native,
                chapter: Some(2),
                theme_id: Some("manuscript".into()),
                ..PdfExportOptions::default()
            },
        )
        .unwrap();
        let bytes = fs::read(&out).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.len() > 200);
    }

    #[cfg(feature = "native-pdf")]
    #[test]
    fn export_pdf_native_article_columns() {
        let dir = tempdir().unwrap();
        let tes = dir.path().join("cols.tes");
        fs::write(&tes, crate::fixtures::samples::encode_article_columns()).unwrap();
        let out = dir.path().join("article_columns.pdf");
        export_pdf(
            &tes,
            &out,
            &PdfExportOptions {
                backend: PdfBackend::Native,
                ..PdfExportOptions::default()
            },
        )
        .unwrap();
        let bytes = fs::read(&out).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.len() > 200);
    }

    #[cfg(feature = "native-pdf")]
    #[test]
    fn export_pdf_native_mixed_align() {
        let dir = tempdir().unwrap();
        let tes = dir.path().join("mixed.tes");
        fs::write(&tes, crate::fixtures::samples::encode_mixed_align()).unwrap();
        let out = dir.path().join("mixed_align.pdf");
        export_pdf(
            &tes,
            &out,
            &PdfExportOptions {
                backend: PdfBackend::Native,
                ..PdfExportOptions::default()
            },
        )
        .unwrap();
        let bytes = fs::read(&out).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.len() > 200);
    }

    #[cfg(feature = "native-pdf")]
    fn write_overlay_pack(root: &Path, id: &str, manifest_extra: &str, files: &[(&str, &str)]) {
        let pack = root.join(id);
        fs::create_dir_all(pack.join("themes")).unwrap();
        let manifest = format!(
            r#"{{"id":"{id}","version":"0.0.1","themes":{{"print":"themes/print.css"}}{manifest_extra}}}"#
        );
        fs::write(pack.join("manifest.json"), manifest).unwrap();
        // Invalid as weave CSS on purpose: native emit must not parse theme CSS.
        fs::write(pack.join("themes/print.css"), "body { display: flex; }\n").unwrap();
        for (name, body) in files {
            let path = pack.join(name);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(path, body).unwrap();
        }
    }

    #[cfg(feature = "native-pdf")]
    fn export_overlay(dir: &Path, template_root: &Path, template_id: &str) -> Result<Vec<u8>> {
        let tes = dir.join("note.tes");
        if !tes.is_file() {
            fs::write(&tes, crate::fixtures::v0::encode_note_three_chunks())?;
        }
        let out = dir.join(format!("{template_id}.pdf"));
        export_pdf(
            &tes,
            &out,
            &PdfExportOptions {
                backend: PdfBackend::Native,
                template_root: template_root.to_path_buf(),
                template_id: Some(template_id.to_string()),
                ..PdfExportOptions::default()
            },
        )?;
        Ok(fs::read(&out)?)
    }

    #[cfg(feature = "native-pdf")]
    fn assert_mediabox(bytes: &[u8], size: ariadnes_weave::PageSize) {
        let (w, h) = size.dimensions();
        let needle = format!("/MediaBox [0 0 {} {}]", w as i32, h as i32);
        let text = String::from_utf8_lossy(bytes);
        assert!(text.contains(&needle), "missing {needle}");
    }

    #[cfg(feature = "native-pdf")]
    #[test]
    fn export_pdf_native_page_setup_overlay_changes_pdf() {
        use ariadnes_weave::PageSize;

        let dir = tempdir().unwrap();
        let baseline = export_overlay(dir.path(), &dir.path().join("missing"), "baseline").unwrap();
        assert_mediabox(&baseline, PageSize::A4);

        write_overlay_pack(
            dir.path(),
            "letter",
            "",
            &[("weave.toml", "[page.setup]\npage_size = \"letter\"\n")],
        );
        let letter = export_overlay(dir.path(), dir.path(), "letter").unwrap();
        assert_mediabox(&letter, PageSize::UsLetter);
        assert_ne!(baseline, letter, "page size should change PDF bytes");
        let letter_again = export_overlay(dir.path(), dir.path(), "letter").unwrap();
        assert_eq!(letter, letter_again);

        write_overlay_pack(
            dir.path(),
            "letter-margin",
            "",
            &[(
                "weave.toml",
                "[page.setup]\npage_size = \"letter\"\nmargin_left = 108.0\n",
            )],
        );
        let margin = export_overlay(dir.path(), dir.path(), "letter-margin").unwrap();
        assert_mediabox(&margin, PageSize::UsLetter);
        assert_ne!(letter, margin, "side margin should change PDF bytes");

        write_overlay_pack(
            dir.path(),
            "letter-footer",
            "",
            &[(
                "weave.toml",
                "[page.setup]\npage_size = \"letter\"\npage_number_format = \"page_n\"\npage_number_align = \"left\"\n",
            )],
        );
        let footer = export_overlay(dir.path(), dir.path(), "letter-footer").unwrap();
        assert_mediabox(&footer, PageSize::UsLetter);
        assert_ne!(
            letter, footer,
            "footer format and align should change PDF bytes"
        );
    }

    #[cfg(feature = "native-pdf")]
    #[test]
    fn export_pdf_native_master_page_setup_changes_pdf() {
        use ariadnes_weave::PageSize;

        let dir = tempdir().unwrap();
        let baseline = export_overlay(dir.path(), &dir.path().join("missing"), "baseline").unwrap();
        assert_mediabox(&baseline, PageSize::A4);

        write_overlay_pack(
            dir.path(),
            "wide",
            "",
            &[(
                "tessera.toml",
                "[weave.page.setup]\npage_size = \"widescreen-16x9\"\n",
            )],
        );
        let wide = export_overlay(dir.path(), dir.path(), "wide").unwrap();
        assert_mediabox(&wide, PageSize::Widescreen16x9);
        assert_ne!(baseline, wide);

        write_overlay_pack(
            dir.path(),
            "wide-side",
            "",
            &[(
                "tessera.toml",
                "[weave.page.setup]\npage_size = \"widescreen-16x9\"\nmargin_right = 96.0\npage_number_align = \"end\"\n",
            )],
        );
        let side = export_overlay(dir.path(), dir.path(), "wide-side").unwrap();
        assert_mediabox(&side, PageSize::Widescreen16x9);
        assert_ne!(
            wide, side,
            "master side margin and footer align should change PDF bytes"
        );
    }

    #[cfg(feature = "native-pdf")]
    #[test]
    fn export_pdf_native_weave_css_overlays_toml() {
        use ariadnes_weave::PageSize;

        let dir = tempdir().unwrap();
        let toml = "[page.setup]\npage_size = \"letter\"\nmargin_left = 90.0\npage_number_format = \"page_n\"\n";
        write_overlay_pack(dir.path(), "toml-letter", "", &[("weave.toml", toml)]);
        let letter = export_overlay(dir.path(), dir.path(), "toml-letter").unwrap();
        assert_mediabox(&letter, PageSize::UsLetter);

        write_overlay_pack(
            dir.path(),
            "css-a4",
            "",
            &[
                ("weave.toml", toml),
                ("weave.css", "@page { size: a4; margin-right: 48pt; }\n"),
            ],
        );
        let a4_margin = export_overlay(dir.path(), dir.path(), "css-a4").unwrap();
        assert_mediabox(&a4_margin, PageSize::A4);
        assert_ne!(letter, a4_margin, "CSS page size should overlay TOML");

        write_overlay_pack(
            dir.path(),
            "css-a4-size",
            "",
            &[("weave.toml", toml), ("weave.css", "@page { size: a4; }\n")],
        );
        let a4_only = export_overlay(dir.path(), dir.path(), "css-a4-size").unwrap();
        assert_mediabox(&a4_only, PageSize::A4);
        assert_ne!(
            a4_margin, a4_only,
            "CSS side margin should change PDF bytes"
        );
    }

    #[cfg(feature = "native-pdf")]
    #[test]
    fn export_pdf_native_weave_css_parser_error() {
        let dir = tempdir().unwrap();
        write_overlay_pack(
            dir.path(),
            "badcss",
            "",
            &[("weave.css", "body { display: flex; }\n")],
        );
        let err = export_overlay(dir.path(), dir.path(), "badcss").unwrap_err();
        let message = err.to_string();
        assert!(message.contains("CSS parse error"), "{message}");
        assert!(message.contains("display"), "{message}");
    }

    #[cfg(feature = "native-pdf")]
    #[test]
    fn export_pdf_native_manifest_weave_css_skips_print_css() {
        use ariadnes_weave::PageSize;

        let dir = tempdir().unwrap();
        write_overlay_pack(
            dir.path(),
            "named",
            r#","weave_css":"styles/native.css""#,
            &[
                ("styles/native.css", "@page { size: letter; }\n"),
                ("weave.css", "body { display: flex; }\n"),
            ],
        );
        let bytes = export_overlay(dir.path(), dir.path(), "named").unwrap();
        assert_mediabox(&bytes, PageSize::UsLetter);
    }

    #[cfg(feature = "native-pdf")]
    #[test]
    fn export_pdf_native_color_overlay_none_matches_default() {
        let dir = tempdir().unwrap();
        let tes = sample_doc(dir.path());
        let out_default = dir.path().join("default.pdf");
        let out_none = dir.path().join("none.pdf");

        export_pdf(&tes, &out_default, &PdfExportOptions::default()).unwrap();
        export_pdf(
            &tes,
            &out_none,
            &PdfExportOptions {
                color_overlay: None,
                ..PdfExportOptions::default()
            },
        )
        .unwrap();

        assert_eq!(
            fs::read(&out_default).unwrap(),
            fs::read(&out_none).unwrap()
        );
    }

    #[cfg(feature = "native-pdf")]
    #[test]
    fn export_pdf_native_color_overlay_recolors_without_writing_pack() {
        let dir = tempdir().unwrap();
        let tes = sample_doc(dir.path());
        let pack_root = dir.path().join("packs");
        let pack_dir = pack_root.join("vault");
        fs::create_dir_all(&pack_dir).unwrap();
        let weave_toml = pack_dir.join("weave.toml");
        let original_toml = "[text]\ncolor = \"#111111\"\n";
        fs::write(&weave_toml, original_toml).unwrap();

        let out_paper = dir.path().join("paper.pdf");
        let out_themed = dir.path().join("themed.pdf");

        let base_opts = PdfExportOptions {
            template_root: pack_root,
            template_id: Some("vault".into()),
            ..PdfExportOptions::default()
        };
        export_pdf(&tes, &out_paper, &base_opts).unwrap();
        export_pdf(
            &tes,
            &out_themed,
            &PdfExportOptions {
                color_overlay: Some(PdfColorOverlay {
                    background: Some("#18181b".into()),
                    text: Some("#f4f4f5".into()),
                    accent: Some("#60a5fa".into()),
                }),
                ..base_opts
            },
        )
        .unwrap();

        let paper_bytes = fs::read(&out_paper).unwrap();
        let themed_bytes = fs::read(&out_themed).unwrap();
        assert!(themed_bytes.starts_with(b"%PDF-"));
        assert_ne!(paper_bytes, themed_bytes);
        assert_eq!(fs::read_to_string(&weave_toml).unwrap(), original_toml);
    }

    #[cfg(feature = "native-pdf")]
    #[test]
    fn export_pdf_native_color_overlay_rejects_invalid_hex() {
        let dir = tempdir().unwrap();
        let tes = sample_doc(dir.path());
        let out = dir.path().join("bad.pdf");
        let err = export_pdf(
            &tes,
            &out,
            &PdfExportOptions {
                color_overlay: Some(PdfColorOverlay {
                    background: Some("not-a-color".into()),
                    ..PdfColorOverlay::default()
                }),
                ..PdfExportOptions::default()
            },
        )
        .unwrap_err();
        assert!(matches!(err, TesError::PdfEngine { .. }));
    }

    #[test]
    fn export_pdf_when_chrome_available() {
        let Ok(chrome) = find_chrome() else {
            eprintln!("skipping PDF integration test: no Chrome/Chromium");
            return;
        };
        let dir = tempdir().unwrap();
        let tes = sample_doc(dir.path());
        let out = dir.path().join("out.pdf");
        let templates = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("templates");
        match export_pdf(
            &tes,
            &out,
            &PdfExportOptions {
                template_root: templates,
                theme_id: Some("print".into()),
                chrome_path: Some(chrome),
                backend: PdfBackend::Chromium,
                ..PdfExportOptions::default()
            },
        ) {
            Ok(()) => {
                let bytes = fs::read(&out).unwrap();
                assert!(bytes.starts_with(b"%PDF-"));
                assert!(bytes.len() > 500);
            }
            // Binary present but headless print crashes (GPU/sandbox/host issues).
            Err(TesError::PdfEngine { message }) => {
                eprintln!("skipping PDF integration test: {message}");
            }
            Err(err) => panic!("unexpected PDF export error: {err}"),
        }
    }
}
