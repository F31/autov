//! Provider implementations of ports declared in `autov-contracts`.
//!
//! - [`scene2d::SkiaSceneRenderer`] implements [`Scene2DRenderer`](autov_contracts::ports::Scene2DRenderer)
//!   with `skia-safe` CPU raster rendering.
//! - [`media::FfmpegMediaProvider`] implements the media probe and media
//!   compose ports with a controlled FFmpeg/ffprobe subprocess.
//! - [`SafeSourceFetchProvider`] implements the direct-link source-fetch port
//!   with PublicOnly destination validation and pinned network connections.
//! - [`LocalFileImportProvider`] streams local files with SHA-256/max-byte
//!   checks, format detection and required image/video preview derivatives.
//!
//! Both providers are pure adapters: they do not open databases, call the UI,
//! read host credentials or keep global mutable state. Inputs arrive through
//! the immutable contract structs and outputs are written only to the
//! caller-provided staging paths.

pub mod document_content;
pub mod local_import;
pub mod media;
pub mod scene2d;
pub(crate) mod source_fetch;

pub use local_import::LocalFileImportProvider;
pub use media::FfmpegMediaProvider;
pub use scene2d::{ImageResolver, SkiaSceneRenderer, FRAME_PATTERN};
pub use source_fetch::SafeSourceFetchProvider;
