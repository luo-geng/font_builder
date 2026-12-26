//! 测试/演示辅助：把位图封装为图像型 PDF（模拟扫描仪导出的 PDF）。
//! 仅做 PDF 容器封装与压缩，不参与实际导入流程。

/// 单页版本（委托给多页实现，保持单一实现）。
pub fn wrap_rgb_page_as_pdf(width: u32, height: u32, rgb: &[u8], dpi: f32, codec: &str) -> Result<Vec<u8>, String> {
    wrap_rgb_pages_as_pdf(&[(width, height, rgb.to_vec())], dpi, codec)
}

/// 把多张同 DPI 的 RGB8 位图各封装为一页 PDF（页尺寸 = 像素尺寸 / dpi）。
/// `codec`：`"flate"`（zlib 无损）、`"jpeg"`（DCTDecode）或 `"raw"`。
pub fn wrap_rgb_pages_as_pdf(pages: &[(u32, u32, Vec<u8>)], dpi: f32, codec: &str) -> Result<Vec<u8>, String> {
    if pages.is_empty() { return Err("页列表为空".into()); }
    for (w, h, rgb) in pages {
        if rgb.len() != (*w as usize) * (*h as usize) * 3 {
            return Err(format!("rgb 长度与 {w}x{h} 尺寸不符"));
        }
    }

    // PDF 对象编号规划：1=Catalog, 2=Pages，之后每页 3 个对象（Page, Image XObject, Contents）
    let total_objs = 2 + pages.len() * 3;
    let mut kids = String::new();
    for i in 0..pages.len() {
        kids.push_str(&format!("{} 0 R ", 3 + i * 3));
    }

    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()).into_bytes(),
    ];

    for (i, (w, h, rgb)) in pages.iter().enumerate() {
        let w_pt = *w as f64 * 72.0 / dpi as f64;
        let h_pt = *h as f64 * 72.0 / dpi as f64;
        let page_id = 3 + i * 3;
        let img_id = page_id + 1;
        let content_id = page_id + 2;

        let (filter_entry, stream_data) = match codec {
            "flate" => ("/Filter /FlateDecode".to_string(), miniz_oxide::deflate::compress_to_vec_zlib(rgb, 6)),
            "raw" => (String::new(), rgb.clone()),
            "jpeg" => {
                let mut jpeg = Vec::new();
                let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85);
                encoder.encode(rgb, *w, *h, image::ExtendedColorType::Rgb8)
                    .map_err(|e| format!("JPEG 编码失败: {e}"))?;
                ("/Filter /DCTDecode".to_string(), jpeg)
            }
            other => return Err(format!("未知编码 {other}")),
        };

        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w_pt:.3} {h_pt:.3}] /Resources << /XObject << /Im0 {img_id} 0 R >> >> /Contents {content_id} 0 R >>"
        ).into_bytes());

        let img_dict = format!(
            "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 {filter_entry} /Length {} >>\nstream\n",
            stream_data.len()
        );
        let mut img_obj = img_dict.into_bytes();
        img_obj.extend_from_slice(&stream_data);
        img_obj.extend_from_slice(b"\nendstream");
        objects.push(img_obj);

        let content = format!("q\n{w_pt:.3} 0 0 {h_pt:.3} 0 0 cm\n/Im0 Do\nQ\n");
        let mut content_obj = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
        content_obj.extend_from_slice(content.as_bytes());
        content_obj.extend_from_slice(b"endstream");
        objects.push(content_obj);
    }

    assert_eq!(objects.len(), total_objs);
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref_pos = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for off in &offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n", objects.len() + 1).as_bytes(),
    );
    Ok(out)
}
