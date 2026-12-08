mod config;
mod hls;
mod play_mpv;
#[cfg(feature = "webview")]
mod play_webview;
mod resolve;
mod supervisor;
mod target;

use config::{Backend, Config};
use std::{env, path::PathBuf, process};

const USAGE: &str = "ytlive - phát một YouTube live cố định

Cách dùng:
  ytlive run     chạy bộ giám sát (dùng cho service systemd)
  ytlive play    chạy player một lần (nội bộ, do bộ giám sát gọi)
  ytlive check   kiểm tra cấu hình và thử lấy luồng

Cấu hình đọc từ biến môi trường YTLIVE_CONFIG (mặc định /etc/ytlive.conf).";

#[cfg(feature = "webview")]
fn run_webview(cfg: &Config) -> Result<(), String> {
    play_webview::run(cfg)
}

#[cfg(not(feature = "webview"))]
fn run_webview(_cfg: &Config) -> Result<(), String> {
    Err("bản build này không có backend webview (build với --features webview)".to_string())
}

fn play(cfg: &Config) -> Result<(), String> {
    match cfg.backend {
        Backend::Mpv => play_mpv::run(cfg),
        Backend::WebView => run_webview(cfg),
    }
}

fn check(cfg: &Config) {
    let t = target::parse(&cfg.url);
    println!("URL:        {}", cfg.url);
    println!("Đối tượng:  {t:?}");
    println!("Backend:    {:?}", cfg.backend);
    println!("Tối đa:     {}p", cfg.max_height);
    if cfg.backend == Backend::Mpv {
        match resolve::resolve(&t, cfg.max_height) {
            Ok(u) => println!("Kết quả:    OK, lấy được luồng từ {}", resolve::host_of(&u)),
            Err(e) => {
                eprintln!("Kết quả:    LỖI: {e}");
                process::exit(1);
            }
        }
    } else {
        println!("Kết quả:    backend webview không cần lấy luồng; chạy `ytlive play` để thử.");
    }
}

fn main() {
    let cmd = env::args().nth(1).unwrap_or_else(|| "run".to_string());
    if matches!(cmd.as_str(), "-h" | "--help" | "help") {
        println!("{USAGE}");
        return;
    }

    let path = PathBuf::from(
        env::var("YTLIVE_CONFIG").unwrap_or_else(|_| "/etc/ytlive.conf".to_string()),
    );
    let cfg = match Config::load(&path) {
        Ok(c) => c,
        Err(e) => {
            // Mã 2: service không tự khởi động lại vòng lặp khi cấu hình sai (RestartPreventExitStatus=2)
            eprintln!("Lỗi cấu hình ({}): {e}", path.display());
            process::exit(2);
        }
    };

    match cmd.as_str() {
        "run" => supervisor::run(&cfg, &path),
        "play" => match play(&cfg) {
            Ok(()) => process::exit(0),
            Err(e) => {
                eprintln!("Lỗi: {e}");
                process::exit(1);
            }
        },
        "check" => check(&cfg),
        _ => {
            eprintln!("{USAGE}");
            process::exit(1);
        }
    }
}
