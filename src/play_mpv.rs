//! Backend mpv: lấy URL luồng H.264, phát thẳng ra màn hình bằng DRM với giải mã phần cứng.

use crate::{config::Config, resolve, target};
use std::{io::ErrorKind, process::Command};

pub fn run(cfg: &Config) -> Result<(), String> {
    let t = target::parse(&cfg.url);
    eprintln!("[mpv] đối tượng: {t:?}");

    let stream = resolve::resolve(&t, cfg.max_height)?;
    eprintln!("[mpv] đã lấy luồng từ {}", resolve::host_of(&stream));

    let mut cmd = Command::new("mpv");
    cmd.args([
        "--no-config",
        "--vo=drm",
        "--hwdec=v4l2m2m-copy",
        "--fs",
        "--no-input-terminal",
        "--msg-level=all=warn",
        "--osc=no",
        "--osd-level=0",
        "--audio-display=no",
        "--ytdl=no",
        "--cache=yes",
        "--cache-secs=10",
        "--demuxer-max-bytes=20MiB",
        "--demuxer-max-back-bytes=4MiB",
        "--demuxer-readahead-secs=10",
        "--network-timeout=15",
        "--framedrop=vo",
    ]);
    cmd.arg(format!("--user-agent={}", resolve::UA));
    // Tham số người dùng đặt sau cùng nên ghi đè được mặc định ở trên
    cmd.args(&cfg.mpv_args);
    cmd.arg(&stream);
    cmd.env("MALLOC_ARENA_MAX", "2");

    let status = cmd.status().map_err(|e| {
        if e.kind() == ErrorKind::NotFound {
            "mpv chưa được cài (sudo apt install mpv)".to_string()
        } else {
            format!("không chạy được mpv: {e}")
        }
    })?;

    if status.success() {
        eprintln!("[mpv] mpv kết thúc bình thường (live có thể đã dừng)");
        Ok(())
    } else {
        Err(format!("mpv thoát với mã {status}"))
    }
}
