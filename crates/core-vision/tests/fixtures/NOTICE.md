# 测试夹具来源说明（Apache-2.0）

以下文件来自 Mozilla `pdf.js` 项目的测试样本库（仅用于 `core-vision` 自动化测试，验证光栅化器对外部 PDF 编码的兼容性，不进入软件发布产物）：

- `jbig2_symbol_offset.pdf` ← `https://github.com/mozilla/pdf.js/blob/master/test/pdfs/jbig2_symbol_offset.pdf`
- `perf_codecs_jbig2.pdf` ← `https://github.com/mozilla/pdf.js/blob/master/test/pdfs/perf_codecs_jbig2.pdf`
- `perf_codecs_ccitt.pdf` ← `https://github.com/mozilla/pdf.js/blob/master/test/pdfs/perf_codecs_ccitt.pdf`

原始许可证：Apache License 2.0（https://www.apache.org/licenses/LICENSE-2.0），版权归属 Mozilla 及 pdf.js 贡献者。

## 基准参考图

`perf_codecs_jbig2_expected_150dpi.png` 与 `perf_codecs_ccitt_expected_150dpi.png` 是用 MuPDF 对同名 pdf.js 测试 PDF 做 150 DPI 灰度光栅化得到的像素基准图（仅作为测试期望值，不进入软件发布产物）。
