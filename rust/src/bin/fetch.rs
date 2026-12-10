//! 网页抓取调试器：fetch <url> [--all]
use docfmt::web;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(url) = args.next() else {
        eprintln!("用法：fetch <url> [--all]");
        std::process::exit(2);
    };
    let all = args.any(|a| a == "--all");
    match web::fetch(&url) {
        Ok(doc) => {
            println!("TITLE: {}", doc.title);
            println!("BLOCKS: {}", doc.blocks.len());
            let mut chars = 0usize;
            for (i, b) in doc.blocks.iter().enumerate() {
                match b {
                    docfmt::model::Block::Para(p) => {
                        chars += p.text.chars().count();
                        if all || i < 12 {
                            println!("[{}] {}", i, p.text);
                        }
                    }
                    docfmt::model::Block::Table(t) => {
                        println!("[{}] <表格 {}行 x {}列>", i, t.rows.len(), t.cols());
                    }
                }
            }
            println!("CHARS: {chars}");
        }
        Err(e) => {
            eprintln!("FAIL: {e}");
            std::process::exit(1);
        }
    }
}
