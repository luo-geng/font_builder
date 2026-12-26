//! 生成两份开箱即用的示例字帖 PDF（用于直接打开验证阅读器显示，或打印后试扫导入）。

use core_model::Project;
use core_template::{dedupe_writable, generate_template_pdf, get_preset};

fn main() {
    let dir = std::env::args().nth(1).map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("hfw_sample_sheets"));
    let proj_dir = dir.join("示例项目");
    std::fs::create_dir_all(&proj_dir).unwrap();
    let project = if proj_dir.join("project.json").exists() {
        Project::open(&proj_dir).unwrap()
    } else {
        Project::create(&proj_dir, "示例手写字", "Sample Handwriting", "SampleHandwriting").unwrap()
    };

    let pen_chars: Vec<char> = dedupe_writable("的中是在一了有和人这大为中国上国个地到说时要做也得出会着要和好去过天年小都就学自同来三家下后之生能个你好学习我们天天开心见字如面平安喜乐万事顺遂山河故人日月星辰春夏秋冬")
        .into_iter().take(56).collect();
    let p1 = generate_template_pdf(&project, &get_preset("pen_a4").unwrap(), &pen_chars, &dir.join("示例字帖_硬笔.pdf")).unwrap();

    let brush_chars = dedupe_writable("山河故人日月星辰春夏秋冬风雨花鸟山水云天");
    let p2 = generate_template_pdf(&project, &get_preset("brush_a4").unwrap(), &brush_chars[..16.min(brush_chars.len())], &dir.join("示例字帖_毛笔.pdf")).unwrap();

    println!("已生成示例字帖:\n  {}\n  {}", p1.pdf_path.display(), p2.pdf_path.display());
}
