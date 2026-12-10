//! 无界面转换器：用于云主机上的回归验证与批量处理。
//! 用法：convert --in 输入.docx|txt|md --out 输出.docx [--preset official|generic] [--merge]
//!       convert --url 网页地址 --out 输出.docx [--preset official|generic]

use docfmt::{classify, docx, normalize_blocks, preview, spec};
use std::path::PathBuf;

fn main() {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut url: Option<String> = None;
    let mut preset = String::from("official");
    let mut merge = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--in" => input = args.next().map(PathBuf::from),
            "--out" => output = args.next().map(PathBuf::from),
            "--url" => url = args.next(),
            "--preset" => preset = args.next().unwrap_or_default(),
            "--merge" => merge = true,
            "-h" | "--help" => {
                println!(
                    "convert --in <文件> --out <docx> [--preset official|generic] [--merge]\n\
                     convert --url <网址> --out <docx> [--preset ...]"
                );
                return;
            }
            other => {
                eprintln!("未知参数：{other}");
                std::process::exit(2);
            }
        }
    }
    let Some(output) = output else {
        eprintln!("缺少 --out");
        std::process::exit(2);
    };
    let spec = match preset.as_str() {
        "generic" => spec::generic(),
        _ => spec::official(),
    };

    if let Some(url) = url {
        #[cfg(feature = "net")]
        {
            match docfmt::web::fetch(&url) {
                Ok(doc) => {
                    let mut blocks = doc.blocks;
                    classify::classify_blocks(&mut blocks);
                    normalize_blocks(&mut blocks, &spec);
                    classify::classify_blocks(&mut blocks);
                    match docx::write_docx(&blocks, &spec, &output) {
                        Ok(()) => {
                            let pages = preview::layout(&blocks, &spec).page_count();
                            println!(
                                "OK  {} -> {}（{} 块 / 估算 {} 页）",
                                doc.title,
                                output.display(),
                                blocks.len(),
                                pages
                            );
                        }
                        Err(e) => {
                            eprintln!("FAIL {e}");
                            std::process::exit(1);
                        }
                    }
                    return;
                }
                Err(e) => {
                    eprintln!("FAIL {e}");
                    std::process::exit(1);
                }
            }
        }
        #[cfg(not(feature = "net"))]
        {
            eprintln!("FAIL 该构建未启用网页功能（需 --features net）");
            std::process::exit(1);
        }
    }

    let Some(input) = input else {
        eprintln!("缺少 --in 或 --url");
        std::process::exit(2);
    };
    match docfmt::convert_file(&input, &output, &spec, merge) {
        Ok((chars, pages)) => {
            println!(
                "OK  {} 字 / 估算 {} 页 -> {}",
                chars,
                pages,
                output.display()
            );
        }
        Err(e) => {
            eprintln!("FAIL {e}");
            std::process::exit(1);
        }
    }
}
