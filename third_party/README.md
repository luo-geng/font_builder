# third_party：CI 打包工具（随仓库锁定版本）

## `nsis-3.10.zip`

- **用途**：仅 GitHub Actions 在 `windows-latest` 上生成 Windows NSIS 安装器时使用的**编译工具**；不会打进用户下载的安装包，也不是软件运行时依赖。
- **来源（官方原样未修改）**：NSIS 官网 SourceForge 发布的官方二进制 zip `NSIS 3 / 3.10 / nsis-3.10.zip`
  （`https://downloads.sourceforge.net/project/nsis/NSIS%203/3.10/nsis-3.10.zip`）。
- **SHA-256**：`fcdce3229717a2a148e7cda0ab5bdb667f39d8fb33ede1da8dabc336bd5ad110`（CI 解压前强制校验此哈希）。
- **为什么放进仓库而不在 CI 联网下载**：实测 SourceForge 多镜像跳转到不同节点时会给 `Invoke-WebRequest` 返回不同内容导致 SHA256 失败；NSIS 官方 3.10 便携 zip 仅 2.2 MB，随仓库锁定可彻底消除镜像波动，同时固定版本、可离线、可审计。
- **许可证**：未修改的官方分发包，许可证全文在 zip 内的 `nsis-3.10/COPYING`（主体为 zlib/libpng，压缩模块另含 bzip2、LZMA CPL-1.0，均保留原版权与许可声明；NSIS 的 `COPYING` 明确允许原样再分发）。
- **升级方式**：若以后升级 NSIS，下载新的官方 zip 核对官方哈希后替换本文件并同步更新此 README 与 `release.yml` 中的 `NSIS_SHA256`。
