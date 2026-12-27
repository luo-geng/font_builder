//! 预设参数：调用 visioncortex 底层 Cluster::to_compound_path。
//! 注意该底层 API 的角度参数是**弧度**（vtracer 上层包装曾把度数直接透传，本模块显式转弧度）。

#[derive(Debug, Clone, Copy)]
pub struct VectorParams {
    /// 最小连通域面积（像素）：小于该面积的噪点丢弃。
    pub filter_speckle: usize,
    pub corner_threshold_rad: f64,
    pub segment_length_px: f64,
    pub max_iterations: usize,
    pub splice_threshold_rad: f64,
}

/// 根据预设（硬笔保细点、毛笔去飞白杂点保尖角）返回参数。
/// 以 canonical 300 DPI 内切框约 150px 边长为基准：一个正常句号点直径约 8~12px（面积 50+ px²），
/// 因此 pen 阈值 8px² 可保留句号，brush 阈值 18px² 滤飞白浮尘但仍小于句号面积。
pub fn params_for_preset(preset_id: &str) -> VectorParams {
    match preset_id {
        core_template::BRUSH_A4_ID => VectorParams {
            filter_speckle: 18,
            corner_threshold_rad: 50f64.to_radians(),
            segment_length_px: 3.5,
            max_iterations: 10,
            splice_threshold_rad: 0.55,
        },
        core_template::PATCH_A4_ID => VectorParams {
            filter_speckle: 12,
            corner_threshold_rad: 60f64.to_radians(),
            segment_length_px: 3.0,
            max_iterations: 10,
            splice_threshold_rad: 0.5,
        },
        _ => VectorParams { // pen_a4 默认
            filter_speckle: 8,
            corner_threshold_rad: 65f64.to_radians(),
            segment_length_px: 3.0,
            max_iterations: 10,
            splice_threshold_rad: 0.5,
        },
    }
}
