//! 轻量 4 连通连通域标记：不引入 imageproc 的默认 feature 树，一次遍历同时算面积/包围盒/质心。

#[derive(Debug, Clone, Copy)]
pub struct Component {
    pub area: u32,
    pub min_x: u32,
    pub min_y: u32,
    pub max_x: u32,
    pub max_y: u32,
    pub sum_x: u64,
    pub sum_y: u64,
}

impl Component {
    pub fn cx(&self) -> f64 { self.sum_x as f64 / self.area.max(1) as f64 }
    pub fn cy(&self) -> f64 { self.sum_y as f64 / self.area.max(1) as f64 }
    pub fn width(&self) -> u32 { self.max_x - self.min_x + 1 }
    pub fn height(&self) -> u32 { self.max_y - self.min_y + 1 }
}

/// 返回连通域列表与每个像素的标签数组（0 = 背景，1..=N 为连通域编号）。
/// 4 连通（上下左右），与模板笔画/角标物理相连定义一致。
pub fn label_components_4(w: u32, h: u32, fg: &[bool]) -> (Vec<Component>, Vec<u32>) {
    assert_eq!(fg.len(), (w * h) as usize);
    let mut labels = vec![0u32; fg.len()];
    let mut comps: Vec<Component> = Vec::new();
    let mut stack: Vec<usize> = Vec::with_capacity(256);
    let wu = w as usize;

    for start in 0..fg.len() {
        if !fg[start] || labels[start] != 0 {
            continue;
        }
        let id = (comps.len() + 1) as u32;
        labels[start] = id;
        stack.clear();
        stack.push(start);

        let mut area = 0u32;
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (u32::MAX, u32::MAX, 0u32, 0u32);
        let (mut sx, mut sy) = (0u64, 0u64);

        while let Some(idx) = stack.pop() {
            let x = (idx % wu) as u32;
            let y = (idx / wu) as u32;
            area += 1;
            sx += x as u64; sy += y as u64;
            if x < min_x { min_x = x; }
            if x > max_x { max_x = x; }
            if y < min_y { min_y = y; }
            if y > max_y { max_y = y; }

            // 4 邻域
            if x > 0 {
                let n = idx - 1;
                if fg[n] && labels[n] == 0 { labels[n] = id; stack.push(n); }
            }
            if x + 1 < w {
                let n = idx + 1;
                if fg[n] && labels[n] == 0 { labels[n] = id; stack.push(n); }
            }
            if y > 0 {
                let n = idx - wu;
                if fg[n] && labels[n] == 0 { labels[n] = id; stack.push(n); }
            }
            if y + 1 < h {
                let n = idx + wu;
                if fg[n] && labels[n] == 0 { labels[n] = id; stack.push(n); }
            }
        }

        comps.push(Component { area, min_x, min_y, max_x, max_y, sum_x: sx, sum_y: sy });
    }
    (comps, labels)
}

/// 去除面积小于 min_area 的小连通域噪点，返回新的二值图（255=墨，0=白）与清理后剩余墨点数。
pub fn despeckle_mask(mask: &image::GrayImage, min_area: u32) -> (image::GrayImage, usize) {
    let (w, h) = mask.dimensions();
    let fg: Vec<bool> = mask.pixels().map(|p| p.0[0] > 0).collect();
    let (comps, labels) = label_components_4(w, h, &fg);
    let mut keep = vec![false; comps.len() + 1];
    let mut kept_count = 0usize;
    for (i, c) in comps.iter().enumerate() {
        if c.area >= min_area {
            keep[i + 1] = true;
            kept_count += c.area as usize;
        }
    }
    let mut out = image::GrayImage::new(w, h);
    for (idx, px) in out.pixels_mut().enumerate() {
        if keep[labels[idx] as usize] {
            px.0[0] = 255;
        }
    }
    (out, kept_count)
}
