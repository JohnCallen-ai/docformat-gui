# 公文排版助手（Rust 重写版）

> **上游项目**：[KaguraNanaga/docformat-gui](https://github.com/KaguraNanaga/docformat-gui)（Python + tkinter 实现，本项目的版式规则与交互思路均源自此处）。
> **本分支**：由 [JohnCallen-ai](https://github.com/JohnCallen-ai) 联合 AI 完成 Rust 重写与功能创新，不是上游官方版本，请勿向上游提本分支的问题。

一个把**网页公文**、**docx/txt/md** 排成 GB/T 9704—2012 标准版式的桌面工具：单文件 exe，不依赖 Python、不依赖 Office，排版结果直接落成 `.docx`。

## 快速下载（免安装）

**➡️ [下载 Windows 版 exe（v0.1.0）](https://github.com/JohnCallen-ai/docformat-gui/releases/download/v0.1.0/Rust.v0.1.0.exe)**　6,176,768 字节，双击即用，无需 Python、无需安装运行库。

- 全部版本与更新记录：[Releases](https://github.com/JohnCallen-ai/docformat-gui/releases)；
- **打印预览**需本机装有 Word 或 WPS；文档解析与排版全在本机完成，不上传任何内容；
- 完整性校验：`SHA256 = f5b901c5593e4a3cf6c05d54c2e7fa592ff1415d18eebb30e0f12952d289b80e`（与仓库源码构建产物逐字节一致）；
- 想自己编译见「四、构建」。

---

## 一、和上游是什么关系

- 排版规则、预设体系、"格式设置"对话框的组织方式、单文件分发形态，都沿用上游的设计；
- 代码是**从零用 Rust 重写**的，仓库里不含上游 Python 源码，运行时也不需要 Python/tkinter；
- 许可沿用上游的 **PolyForm Noncommercial License 1.0.0**（见 `LICENSE`），仅限非商业用途；
- 上游作者与贡献者保留全部著作权，本分支只对其新增部分主张权利，详见 `NOTICE.md`。

## 二、创新点

| # | 能力 | 上游 | 本分支 |
|---|---|---|---|
| 1 | 运行时 | Python + tkinter，需 PyInstaller 打包 | **纯 Rust 单 exe（约 6 MB）**，无 Python 环境、无运行库依赖 |
| 2 | 预览 | 依赖 Office 打开文件 | **内置自绘分页预览**（实时缩放、版心参考线、页码）+ **Word/WPS 打印预览**（COM，无控制台窗口） |
| 3 | 标题断行 | 按字数硬折 | **均衡断行**：动态规划选断点，避开避头尾字符、约 80 组公文固定词组、数字串 |
| 4 | 层级判定 | 依序号开头判断 | **四层判定**（句末标点 → 独立短段 ≤24 字 → 合段式小标题 → 排比组），支持段内 **run 级混排** |
| 5 | 网页重排版 | 无 | 输入政府/政策/法规网址，自动识别正文容器、过滤噪声、回填标题，通知+《办法》双标题分页 |
| 6 | 格式反推 | 仅预设 | 读回**已排版 docx** 反推字体/字号/行距/缩进，命名保存为自定义预设，支持导入导出 JSON |
| 7 | 设置界面 | 常驻侧栏 + 弹窗 | **大弹窗 + 即时生效 + 取消可回滚**，16 类段落逐类配置 |

细节见 [`docs/创新点.md`](docs/创新点.md)。

## 三、排版口径（本分支的约定，可按需改）

- **标题下空一行**：标题 → 空行 → 主送机关 → 正文；附件标题下同样空一行；
- **附件标题另起一页**：通知 + 《办法》/**《规定》**/条例类，"通知标题 2 号小标宋居中，附件标题 2 号小标宋并强制分页"；
- **章名不拆字**：`第一章　总则`、`第一编　总则`、`第一条　正文`，序号与名称之间一个全角空格，不把"总则"拆成"总　则"；
- 章/条序号支持 `章/编/部/篇/卷`，数字部分支持 1–8 字（`第一百五十一条`、`第一千零一条`、`第一百五十一条之一`）；
- 附件说明序号对齐（`附件：1.…` 与 `2.…` 同列，续行左缩进 5 字）；
- 页码外侧 `— n —`，宋体 14 pt，编号连续。

完整规则见 [`docs/排版口径.md`](docs/排版口径.md)。

## 四、构建

```bash
# Linux 上交叉编译 Windows 单文件 exe，需要 mingw-w64
cargo build --release --target x86_64-pc-windows-gnu --bin docfmt
# 产物：target/x86_64-pc-windows-gnu/release/docfmt.exe
```

命令行工具（便于批量/脚本化）：

```bash
cargo build --release --no-default-features --features net --bin convert
./target/release/convert --url "https://www.gov.cn/....htm" --out 结果.docx
./target/release/convert --in 原文.txt --out 结果.docx --preset official
```

`fetch` 用于调试网页抽取：`DOCFMT_DEBUG=1 ./target/release/fetch "<url>" --all`。

## 五、许可与致谢

- 许可：**PolyForm Noncommercial License 1.0.0**，仅限非商业使用；二次分发请保留 `LICENSE` 与 `NOTICE.md`；
- 致谢上游作者 **[@KaguraNanaga](https://github.com/KaguraNanaga)** 及其贡献者，本项目的版式规则与交互设计大量受益于其工作；
- 本分支由 **JohnCallen-ai** 联合 AI 优化创新，Rust 实现与新增功能版权归 JohnCallen-ai 所有。
