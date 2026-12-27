//! PDF 光栅化、四角定位单应纠偏、QR 查表与格子切片。

mod binarize;
mod cc;
mod homography;
mod import;
mod markers;
mod qr;
mod raster;
pub mod test_support;

pub use binarize::{binarize_single_image, extract_cell_ink};
pub use homography::{Homography, apply_h, compute_homography, warp_rgb_to_canonical};
pub use import::{CellSlice, PageOk, PageOutcome, PdfAnalysis, analyze_pdf_bytes, analyze_pdf_with, commit_pages};
pub use markers::detect_markers_on_gray;
pub use qr::{decode_qr_texts, decode_qr_with_centers, find_page_qr};
pub use raster::{HayroRasterizer, PdfRasterizer, RasterError, RenderedPage};
