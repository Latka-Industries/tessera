//! Catalog layer: the document model stored inside a single `.tes` file.
//!
//! Session writer, mmap reader, chunk payloads, link table, media/slides, and
//! optional `THST` history wire ([`history`]).

pub mod chunk;
pub mod document;
pub mod features;
pub mod file;
pub mod history;
pub mod icon;
pub mod index;
pub mod info;
pub mod layout;
pub mod link;
pub mod media;
pub mod session;
pub mod slide;

pub use chunk::{
    CitePayload, FloatListSource, InlineKind, InlineSpan, ListKind, NoteKind, OrderedListNumbering,
    PendingNote, TEXT_HEADER_MAX_BYTES, TableCell, TableData, TableRow, TextAlign, TextHeader,
    TextRole, decode_text_payload, encode_text_payload, encode_u32_prefixed, split_u32_prefixed,
};
pub use document::{DOC_ID_NAMESPACE, DocumentCatalog, doc_id_from_seed};
pub use features::{
    FeaturePolicyFinding, FeatureSet, KNOWN_FEATURES, ids as feature_ids, is_known_feature,
};
pub use file::TesFile;
pub use history::{
    ChunkManifest, HISTORY_VERSION, HistoryV1, Revision, THST_MAGIC, attach_footer, content_hash,
    decode_footer, encode_footer, footer_suffix_len, revision_id, split_body_and_history,
    usable_file_len,
};
pub use icon::{ICONS, IconDef, icon_by_name, icon_name_for_face_glyph, icon_names};
pub use index::{ChunkIndexEntry, ChunkIndexHeader, ChunkType, Codec};
pub use info::{
    TesInfoReport, format_info_human, format_info_json, format_info_quiet, read_summary_v0,
    read_summary_v0_with,
};
pub use layout::{
    EmAmount, LayoutOp, LayoutPayload, MeasureFrac, PlaceSkip, RuleWidth, VspaceAmount,
};
pub use link::{
    LinkEntry, LinkKind, LinkTarget, OutboundLink, format_internal_destination,
    is_internal_destination, parse_internal_destination, validate_external_uri,
};
pub use media::{
    AttachmentPayload, FigureCrop, FigureLabelAlign, FigureRef, ImagePayload, ImagePlacement,
    base64_decode, base64_encode, normalize_attachment_filename,
};
pub use session::TesWriterSession;
pub use slide::{SlidePayload, SlideRegion};
