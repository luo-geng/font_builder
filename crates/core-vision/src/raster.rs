use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use image::RgbImage;

#[derive(Debug, Clone)]
pub struct RenderedPage {
    pub width: u32,
    pub height: u32,
    /// 紧密排列的 RGB 三通道字节（无行对齐 padding）。
    pub rgb: Vec<u8>,
}

impl RenderedPage {
    pub fn to_rgb_image(&self) -> RgbImage {
        RgbImage::from_raw(self.width, self.height, self.rgb.clone())
            .expect("RenderedPage rgb 长度与尺寸不匹配")
    }

    /// 消费所有权把内部 RGB Vec 直接交给 RgbImage（零深拷贝），供按值并行分析使用。
    pub fn into_rgb_image(self) -> RgbImage {
        RgbImage::from_raw(self.width, self.height, self.rgb)
            .expect("RenderedPage rgb 长度与尺寸不匹配")
    }

    pub fn to_gray_image(&self) -> image::GrayImage {
        rgb_bytes_to_gray(self.width, self.height, &self.rgb)
    }
}

/// Rec.601 整数加权亮度转换（零额外 RGB 拷贝，直接读紧密 RGB 字节）。
pub(crate) fn rgb_bytes_to_gray(w: u32, h: u32, rgb: &[u8]) -> image::GrayImage {
    let mut g = image::GrayImage::new(w, h);
    for (i, px) in g.as_mut().iter_mut().enumerate() {
        let r = rgb[i * 3] as u32;
        let gc = rgb[i * 3 + 1] as u32;
        let b = rgb[i * 3 + 2] as u32;
        *px = ((299 * r + 587 * gc + 114 * b) / 1000) as u8;
    }
    g
}

fn rgba_to_rgb(w: u32, h: u32, rgba: &[u8]) -> Result<Vec<u8>, RasterError> {
    if rgba.len() != (w as usize) * (h as usize) * 4 {
        return Err(RasterError::BadBuffer);
    }
    let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
    for px in rgba.chunks_exact(4) {
        // 背景已填白，premultiplied 在白底上 alpha=255 或已预乘背景色，直接取前三通道
        rgb.push(px[0]);
        rgb.push(px[1]);
        rgb.push(px[2]);
    }
    Ok(rgb)
}

/// 在任意 worker 线程内独立光栅化单页（`RenderCache` 含 Rc 非 Send，必须在当前线程内创建与使用）。
pub(crate) fn render_hayro_page(
    page: &hayro::hayro_syntax::page::Page<'_>,
    scale: f32,
) -> Result<RenderedPage, RasterError> {
    let cache = RenderCache::new();
    let pm = render(
        page,
        &cache,
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE },
    );
    let w = pm.width() as u32;
    let h = pm.height() as u32;
    let rgb = rgba_to_rgb(w, h, pm.data_as_u8_slice())?;
    Ok(RenderedPage { width: w, height: h, rgb })
}

#[derive(Debug, thiserror::Error)]
pub enum RasterError {
    #[error("PDF 解析失败（文件可能损坏或加密）: {0}")]
    PdfParse(String),
    #[error("PDF 没有任何页面")]
    EmptyPdf,
    #[error("光栅化结果像素长度异常")]
    BadBuffer,
}

/// PDF 光栅化抽象：默认纯 Rust `hayro` 实现，不依赖用户安装 poppler/pdfium。
pub trait PdfRasterizer {
    fn render_pages(&self, pdf_bytes: &[u8], dpi: f32) -> Result<Vec<RenderedPage>, RasterError>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct HayroRasterizer;

impl HayroRasterizer {
    pub fn new() -> Self { Self }
}

impl PdfRasterizer for HayroRasterizer {
    fn render_pages(&self, pdf_bytes: &[u8], dpi: f32) -> Result<Vec<RenderedPage>, RasterError> {
        let pdf = Pdf::new(pdf_bytes.to_vec()).map_err(|e| RasterError::PdfParse(format!("{e:?}")))?;
        let pages = pdf.pages();
        if pages.is_empty() {
            return Err(RasterError::EmptyPdf);
        }
        // hayro 的 RenderCache 内部含 RefCell 非 Send；每次 render_pages 在调用线程内建缓存即可。
        // GUI 批量任务在各自 worker 线程调用本函数，天然并行且不跨线程共享缓存。
        let cache = RenderCache::new();
        let interpreter_settings = InterpreterSettings::default();
        let render_settings = RenderSettings::default();
        let scale = (dpi.max(72.0) / 72.0) as f32;

        let mut out = Vec::with_capacity(pages.len());
        for page in pages.iter() {
            let pm = render(
                page,
                &cache,
                &interpreter_settings,
                &render_settings,
                &PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE },
            );
            let w = pm.width() as u32;
            let h = pm.height() as u32;
            let rgb = rgba_to_rgb(w, h, pm.data_as_u8_slice())?;
            out.push(RenderedPage { width: w, height: h, rgb });
        }
        Ok(out)
    }
}
