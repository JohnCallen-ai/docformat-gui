//! 与本机 Word / WPS 协作：打印预览（直接在 Office 里以“打印预览/页面视图”展示排版结果）。
//! 仅 Windows 生效；其他平台提示使用自绘预览。

#[cfg(windows)]
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;
#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// 不弹出控制台窗口（否则每次预览都会闪一个黑框和提示符）
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
fn log_dir() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("公文排版助手")
}

#[cfg(windows)]
fn append_log(lines: &[String]) {
    let dir = log_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("打印预览.log");
    let _ = std::fs::write(path, lines.join("\r\n"));
}

#[cfg(windows)]
fn run_powershell(script_body: &str) -> (bool, String) {
    let dir = log_dir();
    let _ = std::fs::create_dir_all(&dir);
    let ps1 = dir.join("preview.ps1");
    // UTF-8 BOM，避免 PowerShell 把中文路径读成乱码
    let mut bytes: Vec<u8> = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(script_body.as_bytes());
    if std::fs::write(&ps1, bytes).is_err() {
        return (false, "无法写入临时脚本".into());
    }
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            &ps1.to_string_lossy(),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match out {
        Ok(o) => {
            let mut text = String::from_utf8_lossy(&o.stdout).to_string();
            if !o.status.success() {
                text.push_str(&String::from_utf8_lossy(&o.stderr));
            }
            (o.status.success(), text.trim().to_string())
        }
        Err(e) => (false, format!("调用 PowerShell 失败：{e}")),
    }
}

/// 打印预览：用本机 Word / WPS 打开文档并切到“打印预览”视图（不导出 PDF，不改原文件）。
#[cfg(windows)]
pub fn open_precise(docx: &Path, log: &mut Vec<String>) {
    if !docx.exists() {
        log.push("打印预览需要先生成 docx：请先点「开始排版并保存」。".into());
        return;
    }

    let script = format!(
        r#"$ErrorActionPreference = 'Continue'
$src = '{src}'
$app = $null
$used = ''
foreach ($id in @('Word.Application','KWps.Application','Kwps.Application')) {{
  try {{ $app = New-Object -ComObject $id; $used = $id; break }} catch {{ }}
}}
if (-not $app) {{ Write-Output 'NO_OFFICE'; exit 3 }}
try {{
  $app.Visible = $true
  try {{ $app.Activate() }} catch {{ }}
  $doc = $null
  try {{
    foreach ($d in $app.Documents) {{ if ($d.FullName -eq $src) {{ $doc = $d; break }} }}
  }} catch {{ }}
  if ($doc) {{ try {{ $doc.Activate() }} catch {{ }} }}
  else {{ $doc = $app.Documents.Open($src, $false, $true) }}
  try {{
    foreach ($d in @($app.Documents)) {{
      if ($d.FullName -ne $src -and $d.Name -like '预览_*.docx') {{ try {{ $d.Close(0) }} catch {{ }} }}
    }}
  }} catch {{ }}
  $view = 'none'
  try {{
    $app.ActiveWindow.View.Type = 3
    $view = 'printview'
  }} catch {{ }}
  try {{
    $app.ActiveWindow.PrintPreview = $true
    $view = 'printpreview'
  }} catch {{ }}
  try {{ $app.ActiveWindow.Zoom = 100 }} catch {{ }}
  Write-Output ('OK:' + $used + ':' + $view)
}} catch {{
  Write-Output ('ERR:' + $_.Exception.Message)
}}
"#,
        src = docx.to_string_lossy().replace('\'', "''"),
    );

    let (ok, out) = run_powershell(&script);
    let mut lines: Vec<String> = vec![
        format!("打印预览：{}", docx.display()),
        format!("返回：ok={ok} out={out}"),
    ];

    if out.contains("NO_OFFICE") {
        log.push("本机没有安装 Word / WPS，已改为用系统默认程序打开。".into());
        lines.push("未检测到 Word/WPS".into());
        open_docx(docx, log);
    } else if out.starts_with("OK") {
        log.push(format!("已用 {} 打开打印预览。", out.trim_start_matches("OK:")));
    } else {
        let brief: String = out.chars().take(140).collect();
        log.push(format!("Office 预览失败（{brief}），已改为系统默认程序打开。"));
        lines.push("Office 预览失败，回退系统打开".into());
        open_docx(docx, log);
    }
    append_log(&lines);
}

#[cfg(windows)]
pub fn open_docx(docx: &Path, log: &mut Vec<String>) {
    let r = Command::new("cmd")
        .args(["/C", &format!("start \"\" \"{}\"", docx.display())])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    match r {
        Ok(_) => log.push(format!("已在 Word/WPS 中打开：{}", docx.display())),
        Err(e) => log.push(format!("打开文件失败：{e}")),
    }
}

#[cfg(not(windows))]
pub fn open_precise(_docx: &Path, log: &mut Vec<String>) {
    log.push("打印预览依赖本机 Word/WPS，当前系统不可用；请使用自绘预览。".into());
}

#[cfg(not(windows))]
pub fn open_docx(_docx: &Path, log: &mut Vec<String>) {
    log.push("当前系统不支持自动打开 Word 文件。".into());
}
