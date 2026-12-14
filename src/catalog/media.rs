//! Image media payloads, figure references, and inert attachments.
//!
//! Image bytes live in non-reading-order [`super::ChunkType::Image`] chunks.
//! Each use in reading order is a [`super::ChunkType::Figure`] JSON payload that
//! points at an image chunk with alt text, optional caption, placement, and
//! optional per-use scale, crop, and title/caption alignment (THI-778 / THI-785).
//!
//! Generic [`AttachmentPayload`] chunks (`ChunkType::Attachment`) store opaque
//! bytes with a safe basename; readers never auto-extract or execute them.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Result, TesError};
use argus::{LeReader, LeWriter};

/// Soft upper bound on a single image payload (32 MiB).
pub const IMAGE_MAX_BYTES: usize = 32 * 1024 * 1024;

/// Soft upper bound on declared width or height.
pub const IMAGE_MAX_DIMENSION: u32 = 16_384;

/// Soft upper bound on `width_px * height_px`.
pub const IMAGE_MAX_PIXELS: u64 = 50_000_000;

/// Soft upper bound on MIME / alt / caption string lengths.
pub const IMAGE_STRING_MAX: usize = 1024;

/// Optional identity trailer after image bytes (THI-791).
///
/// Omitted entirely when both fields are `None` so older payloads stay
/// byte-identical. New writers append `u32 meta_len | UTF-8 JSON`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
struct ImageIdentityMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    filename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provenance: Option<String>,
}

/// Reusable image bytes (chunk type `2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImagePayload {
    /// IANA media type, e.g. `image/jpeg`.
    pub media_type: String,
    /// Intrinsic width in pixels (0 = unknown).
    pub width_px: u32,
    /// Intrinsic height in pixels (0 = unknown).
    pub height_px: u32,
    /// Raw image bytes (png/jpeg/…); never executed.
    pub data: Vec<u8>,
    /// Optional human basename (Tessprek `\media{filename=…}`; THI-791).
    pub filename: Option<String>,
    /// Optional library / vault provenance key for rename fan-out (THI-791).
    pub provenance: Option<String>,
}

impl ImagePayload {
    /// Validate resource limits without encoding.
    ///
    /// # Errors
    ///
    /// Returns [`TesError::InvalidImage`] if MIME, dimensions, or data violate
    /// the soft resource limits.
    pub fn validate(&self) -> Result<()> {
        validate_media_type_token(&self.media_type, IMAGE_STRING_MAX, |message| {
            TesError::InvalidImage { message }
        })?;
        if !self.media_type.starts_with("image/") {
            return Err(TesError::InvalidImage {
                message: format!(
                    "media_type must start with 'image/', got '{}'",
                    self.media_type
                ),
            });
        }
        if self.width_px > IMAGE_MAX_DIMENSION || self.height_px > IMAGE_MAX_DIMENSION {
            return Err(TesError::InvalidImage {
                message: format!(
                    "dimensions {}x{} exceed {IMAGE_MAX_DIMENSION}",
                    self.width_px, self.height_px
                ),
            });
        }
        let pixels = u64::from(self.width_px).saturating_mul(u64::from(self.height_px));
        if pixels > IMAGE_MAX_PIXELS {
            return Err(TesError::InvalidImage {
                message: format!("pixel count {pixels} exceeds {IMAGE_MAX_PIXELS}"),
            });
        }
        if self.data.is_empty() {
            return Err(TesError::InvalidImage {
                message: "image data must be non-empty".into(),
            });
        }
        if self.data.len() > IMAGE_MAX_BYTES {
            return Err(TesError::InvalidImage {
                message: format!(
                    "image data {} bytes exceeds {IMAGE_MAX_BYTES}",
                    self.data.len()
                ),
            });
        }
        if let Some(name) = &self.filename {
            let normalized = normalize_attachment_filename(name).map_err(|err| match err {
                TesError::InvalidAttachment { message } => TesError::InvalidImage { message },
                other => other,
            })?;
            if normalized != *name {
                return Err(TesError::InvalidImage {
                    message: format!(
                        "filename must be a normalized basename (got '{name}', expected '{normalized}')"
                    ),
                });
            }
        }
        if let Some(prov) = &self.provenance {
            if prov.is_empty() || prov.len() > IMAGE_STRING_MAX {
                return Err(TesError::InvalidImage {
                    message: format!(
                        "provenance must be non-empty and within {IMAGE_STRING_MAX} bytes"
                    ),
                });
            }
            if prov.chars().any(|c| c.is_control()) {
                return Err(TesError::InvalidImage {
                    message: "provenance must not contain control characters".into(),
                });
            }
        }
        Ok(())
    }

    /// Encode: `u32 mime_len | mime | u32 w | u32 h | u64 data_len | data`
    /// plus optional `u32 meta_len | JSON` identity trailer when
    /// [`Self::filename`] / [`Self::provenance`] are set (THI-791).
    ///
    /// # Errors
    ///
    /// Returns validation errors from [`Self::validate`], or
    /// [`TesError::InvalidImage`] if the MIME length does not fit in `u32`.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        self.validate()?;
        let mime = self.media_type.as_bytes();
        let mime_len = u32::try_from(mime.len()).map_err(|_| TesError::InvalidImage {
            message: "media_type too long for u32".into(),
        })?;
        let data_len = self.data.len() as u64;
        let identity = ImageIdentityMeta {
            filename: self.filename.clone(),
            provenance: self.provenance.clone(),
        };
        let meta_bytes = if identity.filename.is_some() || identity.provenance.is_some() {
            Some(serde_json::to_vec(&identity)?)
        } else {
            None
        };
        let meta_extra = meta_bytes.as_ref().map_or(0, |m| 4 + m.len());
        let mut out = Vec::with_capacity(4 + mime.len() + 16 + self.data.len() + meta_extra);
        let mut len_buf = [0u8; 4];
        {
            let mut w = LeWriter::new(&mut len_buf);
            w.put_u32(mime_len);
        }
        out.extend_from_slice(&len_buf);
        out.extend_from_slice(mime);
        let mut dim = [0u8; 16];
        {
            let mut w = LeWriter::new(&mut dim);
            w.put_u32(self.width_px);
            w.put_u32(self.height_px);
            w.put_u64(data_len);
        }
        out.extend_from_slice(&dim);
        out.extend_from_slice(&self.data);
        if let Some(meta) = meta_bytes {
            let meta_len = u32::try_from(meta.len()).map_err(|_| TesError::InvalidImage {
                message: "image identity metadata too long for u32".into(),
            })?;
            let mut meta_len_buf = [0u8; 4];
            {
                let mut w = LeWriter::new(&mut meta_len_buf);
                w.put_u32(meta_len);
            }
            out.extend_from_slice(&meta_len_buf);
            out.extend_from_slice(&meta);
        }
        Ok(out)
    }

    /// Decode an image payload.
    ///
    /// # Errors
    ///
    /// Returns [`TesError::BufferTooSmall`] / [`TesError::InvalidUtf8`] for a
    /// truncated or non-UTF-8 MIME, [`TesError::InvalidImage`] for a bad
    /// identity trailer or failed validation.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let mut r = LeReader::require(bytes, "ImagePayload", 4)?;
        let mime_len = r.take_u32() as usize;
        let rest = &bytes[4..];
        if rest.len() < mime_len {
            return Err(TesError::BufferTooSmall {
                structure: "ImagePayload.media_type",
                need: mime_len,
                got: rest.len(),
            });
        }
        let media_type = std::str::from_utf8(&rest[..mime_len])
            .map_err(|_| TesError::InvalidUtf8 {
                structure: "ImagePayload.media_type",
            })?
            .to_owned();
        let after_mime = &rest[mime_len..];
        let mut r2 = LeReader::require(after_mime, "ImagePayload.dims", 16)?;
        let width_px = r2.take_u32();
        let height_px = r2.take_u32();
        let data_len = r2.take_u64() as usize;
        let data_bytes = &after_mime[16..];
        if data_bytes.len() < data_len {
            return Err(TesError::BufferTooSmall {
                structure: "ImagePayload.data",
                need: data_len,
                got: data_bytes.len(),
            });
        }
        let data = data_bytes[..data_len].to_vec();
        let after_data = &data_bytes[data_len..];
        let (filename, provenance) = if after_data.is_empty() {
            (None, None)
        } else {
            let (meta_bytes, rest) =
                crate::catalog::chunk::split_u32_prefixed(after_data, "ImagePayload.identity")?;
            if !rest.is_empty() {
                return Err(TesError::InvalidImage {
                    message: format!(
                        "trailing bytes after image identity metadata: {}",
                        rest.len()
                    ),
                });
            }
            let meta: ImageIdentityMeta = serde_json::from_slice(meta_bytes)?;
            (meta.filename, meta.provenance)
        };
        let payload = Self {
            media_type,
            width_px,
            height_px,
            data,
            filename,
            provenance,
        };
        payload.validate()?;
        Ok(payload)
    }
}

/// Semantic placement for a figure use (theme maps to CSS).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ImagePlacement {
    /// Block in normal flow.
    #[default]
    Flow,
    /// Edge-to-edge within the content column.
    FullWidth,
    /// Float toward the start (inline-start) side.
    FloatStart,
    /// Float toward the end (inline-end) side.
    FloatEnd,
    /// Inline with surrounding text.
    Inline,
    /// Named template/slide region.
    Region {
        /// Region name from the template pack.
        name: String,
    },
    /// Decorative / background (still requires alt for a11y verify).
    Background,
}

/// Title or caption alignment for one figure use (THI-778).
///
/// `start` / `center` / `end` follow the writing direction. Omitted keeps the
/// theme default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FigureLabelAlign {
    /// Flush to the start edge of the title or caption band.
    Start,
    /// Centered in the band.
    Center,
    /// Flush to the end edge of the band.
    End,
}

impl FigureLabelAlign {
    /// Tessprek / HTML name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Center => "center",
            Self::End => "end",
        }
    }

    /// Parse `start`, `center`, or `end`.
    ///
    /// # Errors
    ///
    /// Returns [`TesError::InvalidFigure`] for any other name, including `justify`.
    pub fn parse(name: &str) -> Result<Self> {
        match name {
            "start" => Ok(Self::Start),
            "center" => Ok(Self::Center),
            "end" => Ok(Self::End),
            _ => Err(TesError::InvalidFigure {
                message: format!("align must be start, center, or end (got {name})"),
            }),
        }
    }
}

/// Crop window on one figure use, in basis points of the source image (THI-785).
///
/// `10_000` is a full edge. Origin is the top-left. A full window is stored as
/// absent. The image bytes stay whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FigureCrop {
    /// Left edge, `0..=10_000`.
    pub x: u16,
    /// Top edge, `0..=10_000`.
    pub y: u16,
    /// Width, `1..=10_000`.
    pub width: u16,
    /// Height, `1..=10_000`.
    pub height: u16,
}

impl FigureCrop {
    /// One basis point of the source edge (`10_000` = the whole edge).
    pub const FULL_BPS: u16 = 10_000;

    /// Build from fractions in `0.0..=1.0`.
    ///
    /// # Errors
    ///
    /// Returns [`TesError::InvalidFigure`] when a fraction is outside `0..=1`,
    /// the window has no area, or it runs past the source edge.
    pub fn from_fractions(x: f32, y: f32, width: f32, height: f32) -> Result<Self> {
        let x = fraction_to_bps(x)?;
        let y = fraction_to_bps(y)?;
        let width = fraction_to_bps(width)?;
        let height = fraction_to_bps(height)?;
        let crop = Self {
            x,
            y,
            width,
            height,
        };
        crop.check()?;
        Ok(crop)
    }

    /// Parse Tessprek `x,y,width,height` fractions.
    ///
    /// # Errors
    ///
    /// Returns [`TesError::InvalidFigure`] for a malformed list or an invalid window.
    pub fn parse_fractions(raw: &str) -> Result<Self> {
        let parts: Vec<&str> = raw.split(',').map(str::trim).collect();
        if parts.len() != 4 {
            return Err(TesError::InvalidFigure {
                message: "crop must be x,y,width,height".into(),
            });
        }
        let mut values = [0.0_f32; 4];
        for (slot, part) in values.iter_mut().zip(parts) {
            *slot = part.parse().map_err(|_| TesError::InvalidFigure {
                message: format!("crop fraction '{part}' is not a number"),
            })?;
        }
        Self::from_fractions(values[0], values[1], values[2], values[3])
    }

    /// Tessprek `x,y,width,height` with trailing zeros trimmed.
    #[must_use]
    pub fn format_fractions(self) -> String {
        format!(
            "{},{},{},{}",
            format_bps(self.x),
            format_bps(self.y),
            format_bps(self.width),
            format_bps(self.height)
        )
    }

    /// True when the window covers the whole source.
    #[must_use]
    pub fn is_full(self) -> bool {
        self.x == 0 && self.y == 0 && self.width >= Self::FULL_BPS && self.height >= Self::FULL_BPS
    }

    fn check(self) -> Result<()> {
        if self.width == 0 || self.height == 0 {
            return Err(TesError::InvalidFigure {
                message: "crop window has no area".into(),
            });
        }
        if u32::from(self.x) + u32::from(self.width) > u32::from(Self::FULL_BPS)
            || u32::from(self.y) + u32::from(self.height) > u32::from(Self::FULL_BPS)
        {
            return Err(TesError::InvalidFigure {
                message: "crop extends past the image".into(),
            });
        }
        Ok(())
    }
}

fn fraction_to_bps(value: f32) -> Result<u16> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(TesError::InvalidFigure {
            message: "crop fractions must be between 0 and 1".into(),
        });
    }
    Ok((value * f32::from(FigureCrop::FULL_BPS)).round() as u16)
}

fn format_bps(bps: u16) -> String {
    format_fixed(u32::from(bps.min(FigureCrop::FULL_BPS)), 10_000, 4)
}

fn format_fixed(value: u32, scale: u32, width: usize) -> String {
    let whole = value / scale;
    let frac = value % scale;
    if frac == 0 {
        return whole.to_string();
    }
    let mut text = format!("{whole}.{frac:0width$}");
    while text.ends_with('0') {
        text.pop();
    }
    text
}

impl ImagePlacement {
    /// Stable `snake_case` name for HTML `data-placement`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Flow => "flow",
            Self::FullWidth => "full_width",
            Self::FloatStart => "float_start",
            Self::FloatEnd => "float_end",
            Self::Inline => "inline",
            Self::Region { .. } => "region",
            Self::Background => "background",
        }
    }
}

/// One contextual use of an image chunk (chunk type `7`, reading-order).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FigureRef {
    /// Target [`ImagePayload`] chunk id in this file.
    pub image_chunk_id: u64,
    /// Required alternative text.
    pub alt_text: String,
    /// Optional title shown above the figure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Optional caption shown under the figure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    /// Semantic placement hint for themes.
    #[serde(default)]
    pub placement: ImagePlacement,
    /// Display scale in thousandths of the fitted size (`1000` = 1).
    ///
    /// Accepted range is `50..=4000` (0.05× through 4×). Omitted keeps the theme fit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_milli: Option<u32>,
    /// Crop window in basis points of the source. Omitted means the whole image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<FigureCrop>,
    /// Alignment of the title band. Omitted keeps the theme default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_align: Option<FigureLabelAlign>,
    /// Alignment of the caption band. Omitted keeps the theme default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_align: Option<FigureLabelAlign>,
}

impl FigureRef {
    /// Fitted display scale (`1` in Tessprek, `1000` here).
    pub const SCALE_FIT: u32 = 1000;
    /// Smallest display scale (`0.05`).
    pub const SCALE_MIN: u32 = 50;
    /// Largest display scale (`4`).
    pub const SCALE_MAX: u32 = 4000;

    /// Parse a Tessprek `scale` decimal into thousandths.
    ///
    /// # Errors
    ///
    /// Returns [`TesError::InvalidFigure`] when the value is not a number or
    /// falls outside `0.05..=4`.
    pub fn parse_scale(raw: &str) -> Result<u32> {
        let value: f32 = raw.parse().map_err(|_| TesError::InvalidFigure {
            message: format!("scale must be a number (got {raw})"),
        })?;
        if !value.is_finite() {
            return Err(TesError::InvalidFigure {
                message: "scale must be a number".into(),
            });
        }
        let milli = (value * (Self::SCALE_FIT as f32)).round();
        if !((Self::SCALE_MIN as f32)..=(Self::SCALE_MAX as f32)).contains(&milli) {
            return Err(TesError::InvalidFigure {
                message: "scale must be between 0.05 and 4".into(),
            });
        }
        Ok(milli as u32)
    }

    /// Tessprek `scale` decimal for a stored thousandths value.
    #[must_use]
    pub fn format_scale(milli: u32) -> String {
        format_fixed(milli, Self::SCALE_FIT, 3)
    }

    /// Validate alt text, scale, crop, and string bounds.
    ///
    /// # Errors
    ///
    /// Returns [`TesError::InvalidFigure`] if `image_chunk_id`, alt text,
    /// caption, region name, scale, or crop fails validation.
    pub fn validate(&self) -> Result<()> {
        if self.image_chunk_id == 0 {
            return Err(TesError::InvalidFigure {
                message: "image_chunk_id must be non-zero".into(),
            });
        }
        let alt = self.alt_text.trim();
        if alt.is_empty() {
            return Err(TesError::InvalidFigure {
                message: "alt_text is required".into(),
            });
        }
        if self.alt_text.len() > IMAGE_STRING_MAX {
            return Err(TesError::InvalidFigure {
                message: format!("alt_text exceeds {IMAGE_STRING_MAX} bytes"),
            });
        }
        if let Some(title) = &self.title
            && (title.is_empty() || title.len() > IMAGE_STRING_MAX)
        {
            return Err(TesError::InvalidFigure {
                message: format!("title must be non-empty and within {IMAGE_STRING_MAX} bytes"),
            });
        }
        if let Some(caption) = &self.caption
            && (caption.is_empty() || caption.len() > IMAGE_STRING_MAX)
        {
            return Err(TesError::InvalidFigure {
                message: format!("caption must be non-empty and within {IMAGE_STRING_MAX} bytes"),
            });
        }
        if let ImagePlacement::Region { name } = &self.placement
            && (name.is_empty() || name.len() > IMAGE_STRING_MAX)
        {
            return Err(TesError::InvalidFigure {
                message: "region name must be non-empty and within limits".into(),
            });
        }
        if let Some(scale) = self.scale_milli
            && !(Self::SCALE_MIN..=Self::SCALE_MAX).contains(&scale)
        {
            return Err(TesError::InvalidFigure {
                message: "scale must be between 0.05 and 4".into(),
            });
        }
        if let Some(crop) = self.crop {
            crop.check()?;
        }
        Ok(())
    }

    /// Drop a full-image crop so the stored figure stays on the unclipped path.
    fn without_full_crop(mut self) -> Self {
        if self.crop.is_some_and(FigureCrop::is_full) {
            self.crop = None;
        }
        self
    }

    /// Serialize as UTF-8 JSON.
    ///
    /// # Errors
    ///
    /// Returns validation errors from [`Self::validate`], or [`TesError::Json`]
    /// if serialization fails.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let figure = self.clone().without_full_crop();
        figure.validate()?;
        Ok(serde_json::to_vec(&figure)?)
    }

    /// Parse a figure payload from UTF-8 JSON.
    ///
    /// # Errors
    ///
    /// Returns [`TesError::Json`] on malformed JSON, or validation errors from
    /// [`Self::validate`].
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let figure: Self = serde_json::from_slice(bytes)?;
        let figure = figure.without_full_crop();
        figure.validate()?;
        Ok(figure)
    }
}

/// Soft upper bound on a single attachment payload (64 MiB).
pub const ATTACHMENT_MAX_BYTES: usize = 64 * 1024 * 1024;

/// Soft upper bound on attachment count per file.
pub const ATTACHMENT_MAX_COUNT: usize = 64;

/// Soft upper bound on aggregate attachment bytes per file.
pub const ATTACHMENT_MAX_AGGREGATE_BYTES: u64 = 128 * 1024 * 1024;

/// Soft upper bound on media-type / caption string lengths.
pub const ATTACHMENT_STRING_MAX: usize = 1024;

/// Soft upper bound on safe basename length.
pub const ATTACHMENT_FILENAME_MAX: usize = 255;

const DENIED_SUFFIXES: &[&str] = &[
    "exe", "bat", "cmd", "com", "msi", "scr", "ps1", "vbs", "js", "mjs", "cjs", "sh", "bash",
    "zsh", "dll", "so", "dylib", "jar", "app", "html", "htm", "svg", "wasm",
];

const DENIED_MEDIA_TYPES: &[&str] = &[
    "application/javascript",
    "text/javascript",
    "application/x-javascript",
    "application/ecmascript",
    "text/ecmascript",
    "application/x-msdownload",
    "application/x-msdos-program",
    "application/x-executable",
    "application/x-sharedlib",
    "application/x-sh",
    "application/x-shellscript",
    "text/x-shellscript",
    "text/html",
    "application/xhtml+xml",
    "application/wasm",
    "image/svg+xml",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct AttachmentMeta {
    media_type: String,
    filename: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    caption: Option<String>,
    sha256: String,
}

/// Inert attachment bytes (chunk type `8`, reading-order).
///
/// Integrity hash proves identity, not safety. Preview/export never executes the
/// payload; downloads use `Content-Disposition: attachment` + `nosniff`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentPayload {
    /// IANA media type, e.g. `application/pdf`.
    pub media_type: String,
    /// Safe basename only (no path separators or `..`).
    pub filename: String,
    /// Optional caption shown with the attachment listing.
    pub caption: Option<String>,
    /// Lowercase hex SHA-256 of [`Self::data`].
    pub sha256: String,
    /// Opaque bytes; never executed by Tessera.
    pub data: Vec<u8>,
}

impl AttachmentPayload {
    /// Build a payload, computing `sha256` from `data`.
    ///
    /// # Errors
    ///
    /// Returns [`TesError::InvalidAttachment`] if filename, media type, or size
    /// limits fail validation.
    pub fn new(
        media_type: impl Into<String>,
        filename: impl AsRef<str>,
        data: Vec<u8>,
        caption: Option<String>,
    ) -> Result<Self> {
        let filename = normalize_attachment_filename(filename.as_ref())?;
        let payload = Self {
            media_type: media_type.into(),
            filename,
            caption,
            sha256: sha256_hex(&data),
            data,
        };
        payload.validate()?;
        Ok(payload)
    }

    /// Validate resource limits, filename safety, and integrity hash.
    ///
    /// # Errors
    ///
    /// Returns [`TesError::InvalidAttachment`] on limit, deny-list, or hash
    /// mismatches.
    pub fn validate(&self) -> Result<()> {
        validate_media_type_token(&self.media_type, ATTACHMENT_STRING_MAX, |message| {
            TesError::InvalidAttachment { message }
        })?;
        let media_lc = self.media_type.to_ascii_lowercase();
        if DENIED_MEDIA_TYPES
            .iter()
            .any(|denied| media_lc == *denied || media_lc.starts_with(&format!("{denied};")))
        {
            return Err(TesError::InvalidAttachment {
                message: format!(
                    "media_type '{}' is denied for inert attachments (executable/script)",
                    self.media_type
                ),
            });
        }

        let filename = normalize_attachment_filename(&self.filename)?;
        if filename != self.filename {
            return Err(TesError::InvalidAttachment {
                message: format!(
                    "filename must be a normalized basename (got '{}', expected '{filename}')",
                    self.filename
                ),
            });
        }
        if let Some(ext) = filename
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            && DENIED_SUFFIXES.iter().any(|s| *s == ext)
        {
            return Err(TesError::InvalidAttachment {
                message: format!("filename suffix '.{ext}' is denied for inert attachments"),
            });
        }

        if let Some(caption) = &self.caption
            && caption.len() > ATTACHMENT_STRING_MAX
        {
            return Err(TesError::InvalidAttachment {
                message: format!("caption exceeds {ATTACHMENT_STRING_MAX} bytes"),
            });
        }

        if self.data.is_empty() {
            return Err(TesError::InvalidAttachment {
                message: "attachment data must be non-empty".into(),
            });
        }
        if self.data.len() > ATTACHMENT_MAX_BYTES {
            return Err(TesError::InvalidAttachment {
                message: format!(
                    "attachment data {} bytes exceeds {ATTACHMENT_MAX_BYTES}",
                    self.data.len()
                ),
            });
        }

        let expected = sha256_hex(&self.data);
        if !self.sha256.eq_ignore_ascii_case(&expected) {
            return Err(TesError::InvalidAttachment {
                message: format!(
                    "sha256 mismatch: declared '{}', computed '{expected}'",
                    self.sha256
                ),
            });
        }
        if self.sha256.len() != 64 || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(TesError::InvalidAttachment {
                message: "sha256 must be 64 lowercase hex characters".into(),
            });
        }
        Ok(())
    }

    /// Encode: `u32 meta_len | UTF-8 JSON meta | data`.
    ///
    /// # Errors
    ///
    /// Returns validation or length errors.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        self.validate()?;
        let meta = AttachmentMeta {
            media_type: self.media_type.clone(),
            filename: self.filename.clone(),
            caption: self.caption.clone(),
            sha256: self.sha256.to_ascii_lowercase(),
        };
        let meta_bytes = serde_json::to_vec(&meta)?;
        if u32::try_from(meta_bytes.len()).is_err() {
            return Err(TesError::InvalidAttachment {
                message: "attachment metadata too long for u32".into(),
            });
        }
        Ok(crate::catalog::chunk::encode_u32_prefixed(
            &meta_bytes,
            &self.data,
        ))
    }

    /// Decode an attachment payload.
    ///
    /// # Errors
    ///
    /// Returns buffer / JSON / validation errors.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let (meta_bytes, data) =
            crate::catalog::chunk::split_u32_prefixed(bytes, "AttachmentPayload")?;
        let meta: AttachmentMeta = serde_json::from_slice(meta_bytes)?;
        let payload = Self {
            media_type: meta.media_type,
            filename: meta.filename,
            caption: meta.caption,
            sha256: meta.sha256,
            data: data.to_vec(),
        };
        payload.validate()?;
        Ok(payload)
    }
}

/// Normalize to a basename: reject absolute paths, `..`, and empty names.
///
/// # Errors
///
/// Returns [`TesError::InvalidAttachment`] when the name is unsafe.
pub fn normalize_attachment_filename(name: &str) -> Result<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(TesError::InvalidAttachment {
            message: "filename must be non-empty".into(),
        });
    }
    if trimmed.len() > ATTACHMENT_FILENAME_MAX {
        return Err(TesError::InvalidAttachment {
            message: format!("filename exceeds {ATTACHMENT_FILENAME_MAX} bytes"),
        });
    }
    if trimmed.contains('\0') || trimmed.chars().any(char::is_control) {
        return Err(TesError::InvalidAttachment {
            message: "filename must not contain control characters".into(),
        });
    }
    if trimmed.contains(['/', '\\']) || trimmed == ".." || trimmed.contains("..") {
        return Err(TesError::InvalidAttachment {
            message: "filename must be a basename without path separators or '..'".into(),
        });
    }
    // Reject Windows drive prefixes like `C:foo`.
    if trimmed.len() >= 2 && trimmed.as_bytes()[1] == b':' {
        return Err(TesError::InvalidAttachment {
            message: "filename must not include a drive prefix".into(),
        });
    }
    Ok(trimmed.to_owned())
}

fn validate_media_type_token(
    media_type: &str,
    max_len: usize,
    err: impl Fn(String) -> TesError,
) -> Result<()> {
    if media_type.is_empty() || media_type.len() > max_len {
        return Err(err(format!(
            "media_type length {} out of range 1..={max_len}",
            media_type.len()
        )));
    }
    if media_type.contains(['\0', '\n', '\r']) {
        return Err(err("media_type must be a single-line token".into()));
    }
    Ok(())
}

fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = std::fmt::Write::write_fmt(&mut out, format_args!("{byte:02x}"));
    }
    out
}

/// Standard Base64 (RFC 4648) for data-URI HTML embeds.
pub fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map_or(0, u32::from);
        let b2 = chunk.get(2).copied().map_or(0, u32::from);
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Decode standard Base64 (RFC 4648), ignoring whitespace.
///
/// # Errors
///
/// Returns an error string when the input is truncated or contains invalid chars.
pub fn base64_decode(input: &str) -> std::result::Result<Vec<u8>, String> {
    fn val(c: u8) -> std::result::Result<u8, String> {
        match c {
            b'A'..=b'Z' => Ok(c - b'A'),
            b'a'..=b'z' => Ok(c - b'a' + 26),
            b'0'..=b'9' => Ok(c - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            other => Err(format!("invalid base64 byte {other}")),
        }
    }

    let filtered: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !filtered.len().is_multiple_of(4) {
        return Err("base64 length not a multiple of 4".into());
    }
    let mut out = Vec::with_capacity(filtered.len() / 4 * 3);
    for chunk in filtered.as_chunks::<4>().0 {
        let pad = usize::from(chunk[2] == b'=') + usize::from(chunk[3] == b'=');
        let n0 = val(chunk[0])?;
        let n1 = val(chunk[1])?;
        let n2 = if chunk[2] == b'=' { 0 } else { val(chunk[2])? };
        let n3 = if chunk[3] == b'=' { 0 } else { val(chunk[3])? };
        let n =
            (u32::from(n0) << 18) | (u32::from(n1) << 12) | (u32::from(n2) << 6) | u32::from(n3);
        out.push(((n >> 16) & 0xff) as u8);
        if pad < 2 {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if pad < 1 {
            out.push((n & 0xff) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_payload_round_trip() {
        let img = ImagePayload {
            media_type: "image/png".into(),
            width_px: 2,
            height_px: 2,
            data: vec![1, 2, 3, 4],
            filename: None,
            provenance: None,
        };
        let bytes = img.to_bytes().unwrap();
        let back = ImagePayload::from_bytes(&bytes).unwrap();
        assert_eq!(back, img);
    }

    #[test]
    fn image_payload_identity_trailer_round_trip() {
        let img = ImagePayload {
            media_type: "image/png".into(),
            width_px: 2,
            height_px: 2,
            data: vec![1, 2, 3, 4],
            filename: Some("hero.png".into()),
            provenance: Some("media:stub-1".into()),
        };
        let bytes = img.to_bytes().unwrap();
        let bare = ImagePayload {
            filename: None,
            provenance: None,
            ..img.clone()
        }
        .to_bytes()
        .unwrap();
        assert!(bytes.len() > bare.len(), "trailer should extend payload");
        let back = ImagePayload::from_bytes(&bytes).unwrap();
        assert_eq!(back, img);
    }

    #[test]
    fn figure_ref_round_trip_and_requires_alt() {
        let figure = FigureRef {
            image_chunk_id: 3,
            alt_text: "Forest trail".into(),
            title: None,
            caption: Some("Morning light".into()),
            placement: ImagePlacement::FullWidth,
            scale_milli: None,
            crop: None,
            title_align: None,
            caption_align: None,
        };
        let bytes = figure.to_bytes().unwrap();
        let back = FigureRef::from_bytes(&bytes).unwrap();
        assert_eq!(back, figure);

        let bad = FigureRef {
            image_chunk_id: 3,
            alt_text: "   ".into(),
            title: None,
            caption: None,
            placement: ImagePlacement::Flow,
            scale_milli: None,
            crop: None,
            title_align: None,
            caption_align: None,
        };
        assert!(matches!(
            bad.to_bytes(),
            Err(TesError::InvalidFigure { .. })
        ));
    }

    #[test]
    fn figure_ref_legacy_json_omits_display_fields() {
        let raw = br#"{"image_chunk_id":3,"alt_text":"Forest trail","caption":"Morning light","placement":"full_width"}"#;
        let figure = FigureRef::from_bytes(raw).unwrap();
        assert_eq!(figure.scale_milli, None);
        assert_eq!(figure.crop, None);
        assert_eq!(figure.title_align, None);
        assert_eq!(figure.caption_align, None);
        let stored = String::from_utf8(figure.to_bytes().unwrap()).unwrap();
        assert!(!stored.contains("scale_milli"));
        assert!(!stored.contains("title_align"));
    }

    #[test]
    fn figure_ref_scale_and_crop_round_trip() {
        let crop = FigureCrop::from_fractions(0.25, 0.0, 0.5, 1.0).unwrap();
        assert_eq!(crop.format_fractions(), "0.25,0,0.5,1");
        let figure = FigureRef {
            image_chunk_id: 3,
            alt_text: "Forest trail".into(),
            title: Some("Hero".into()),
            caption: Some("Morning light".into()),
            placement: ImagePlacement::Flow,
            scale_milli: Some(FigureRef::parse_scale("0.5").unwrap()),
            crop: Some(crop),
            title_align: Some(FigureLabelAlign::Center),
            caption_align: Some(FigureLabelAlign::End),
        };
        assert_eq!(figure.scale_milli, Some(500));
        let back = FigureRef::from_bytes(&figure.to_bytes().unwrap()).unwrap();
        assert_eq!(back, figure);

        let full = FigureCrop::from_fractions(0.0, 0.0, 1.0, 1.0).unwrap();
        let mut cleared = figure.clone();
        cleared.crop = Some(full);
        let stored = FigureRef::from_bytes(&cleared.to_bytes().unwrap()).unwrap();
        assert_eq!(stored.crop, None);

        assert!(FigureRef::parse_scale("0.01").is_err());
        assert!(FigureCrop::parse_fractions("0,0,0,1").is_err());
        assert!(FigureCrop::parse_fractions("0.9,0,0.2,1").is_err());
        assert!(FigureLabelAlign::parse("justify").is_err());
    }

    #[test]
    fn attachment_payload_round_trip_and_denies_exe() {
        let att = AttachmentPayload::new(
            "application/pdf",
            "report.pdf",
            b"%PDF-1.4 demo".to_vec(),
            Some("Q2 notes".into()),
        )
        .unwrap();
        let bytes = att.to_bytes().unwrap();
        let back = AttachmentPayload::from_bytes(&bytes).unwrap();
        assert_eq!(back, att);

        assert!(matches!(
            AttachmentPayload::new("application/pdf", "../x.pdf", b"x".to_vec(), None),
            Err(TesError::InvalidAttachment { .. })
        ));
        assert!(matches!(
            AttachmentPayload::new("application/javascript", "x.js", b"alert(1)".to_vec(), None),
            Err(TesError::InvalidAttachment { .. })
        ));
        assert!(matches!(
            normalize_attachment_filename("/tmp/a.pdf"),
            Err(TesError::InvalidAttachment { .. })
        ));
    }

    #[test]
    fn base64_known_vector() {
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
    }
}
