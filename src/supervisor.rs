//! Bộ giám sát: chạy player như tiến trình con, tự khởi động lại khi nó thoát,
//! khi RAM khả dụng quá thấp, hoặc theo chu kỳ định sẵn (để chống phình bộ nhớ khi chạy nhiều ngày).

use crate::config::Config;
use std::{
    env, fs,
    path::Path,
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

const POLL: Duration = Duration::from_secs(15);
/// 40 lần x 15 giây = 10 phút một dòng log "còn sống"
const HEARTBEAT_TICKS: u64 = 40;

pub fn parse_mem_available_mb(meminfo: &str) -> Option<u64> {
    let line = meminfo.lines().find(|l| l.starts_with("MemAvailable:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024)
}

fn mem_available_mb() -> Option<u64> {
    parse_mem_available_mb(&fs::read_to_string("/proc/meminfo").ok()?)
}

/// Dừng nhẹ nhàng (SIGTERM), sau 5 giây mà chưa thoát thì SIGKILL.
fn stop(child: &mut Child) {
    let pid = child.id().to_string();
    let _ = Command::new("kill").arg("-TERM").arg(&pid).status();
    for _ in 0..50 {
        if let Ok(Some(_)) = child.try_wait() {
            return;
        }
        thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub fn run(cfg: &Config, config_path: &Path) -> ! {
    let exe = match env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("[supervisor] không xác định được đường dẫn chương trình: {e}");
            std::process::exit(1);
        }
    };
    let max_uptime = if cfg.restart_hours == 0 {
        None
    } else {
        Some(Duration::from_secs(cfg.restart_hours * 3600))
    };
    eprintln!(
        "[supervisor] bắt đầu: backend={:?}, tối đa {}p, khởi động lại mỗi {}h, RAM khả dụng tối thiểu {} MB",
        cfg.backend, cfg.max_height, cfg.restart_hours, cfg.min_avail_mb
    );

    let mut backoff: u64 = 5;
    loop {
        let started = Instant::now();
        let spawned = Command::new(&exe)
            .arg("play")
            .env("YTLIVE_CONFIG", config_path)
            .env("MALLOC_ARENA_MAX", "2")
            .spawn();
        let mut child = match spawned {
            Ok(c) => c,
            Err(e) => {
                eprintln!("[supervisor] không chạy được tiến trình player: {e}");
                thread::sleep(Duration::from_secs(30));
                continue;
            }
        };
        eprintln!("[supervisor] đã chạy player (pid {})", child.id());

        let mut low_mem_strikes: u32 = 0;
        let mut ticks: u64 = 0;
        let reason: String = loop {
            thread::sleep(POLL);
            ticks += 1;

            match child.try_wait() {
                Ok(Some(status)) => break format!("player đã thoát ({status})"),
                Ok(None) => {}
                Err(e) => break format!("lỗi kiểm tra tiến trình: {e}"),
            }

            if let Some(max) = max_uptime {
                if started.elapsed() >= max {
                    break "đến hạn khởi động lại định kỳ".to_string();
                }
            }

            let avail = mem_available_mb();
            match avail {
                Some(m) if m < cfg.min_avail_mb => {
                    low_mem_strikes += 1;
                    if low_mem_strikes >= 2 {
                        break format!("RAM khả dụng chỉ còn {m} MB");
                    }
                }
                _ => low_mem_strikes = 0,
            }

            if ticks % HEARTBEAT_TICKS == 0 {
                if let Some(m) = avail {
                    eprintln!(
                        "[supervisor] player chạy được {} phút, RAM khả dụng {m} MB",
                        started.elapsed().as_secs() / 60
                    );
                }
            }
        };

        eprintln!("[supervisor] khởi động lại player: {reason}");
        if let Ok(None) = child.try_wait() {
            stop(&mut child);
        }

        // Chạy ổn định lâu thì reset thời gian chờ; chết sớm liên tục thì tăng dần (tối đa 5 phút)
        // để không dồn dập gọi YouTube.
        backoff = if started.elapsed() > Duration::from_secs(120) {
            5
        } else {
            (backoff * 2).min(300)
        };
        eprintln!("[supervisor] chờ {backoff}s rồi chạy lại");
        thread::sleep(Duration::from_secs(backoff));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_meminfo() {
        let s = "MemTotal:  420000 kB\nMemFree: 1000 kB\nMemAvailable:  204800 kB\n";
        assert_eq!(parse_mem_available_mb(s), Some(200));
        assert_eq!(parse_mem_available_mb("MemTotal: 1 kB"), None);
    }
}
