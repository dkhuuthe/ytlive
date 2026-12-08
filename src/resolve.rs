//! Lấy URL luồng HLS của một live YouTube cho backend mpv.
//! Thứ tự thử: (1) đọc trang video, (2) streamlink, (3) yt-dlp.
//! Chương trình không ghi URL luồng ra log vì URL chứa thông tin phiên.

use crate::{hls, target::Target};
use serde_json::Value;
use std::{io::ErrorKind, process::Command, time::Duration};

pub const UA: &str = "Mozilla/5.0 (X11; Linux aarch64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

pub fn page_url(t: &Target) -> String {
    match t {
        Target::Video(id) => format!("https://www.youtube.com/watch?v={id}"),
        Target::Channel(c) => format!("https://www.youtube.com/channel/{c}/live"),
        Target::Page(u) => u.clone(),
    }
}

/// Chỉ lấy tên máy chủ từ URL, dùng để ghi log mà không lộ phần còn lại.
pub fn host_of(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    rest.split('/').next().unwrap_or("?").to_string()
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent(UA)
        .timeout(Duration::from_secs(20))
        .build()
}

/// Mô tả lỗi mạng mà không kèm URL.
fn err_text(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, _) => format!("HTTP {code}"),
        ureq::Error::Transport(t) => format!("lỗi mạng: {}", t.kind()),
    }
}

fn fetch(agent: &ureq::Agent, url: &str, consent_cookie: bool) -> Result<String, String> {
    let mut req = agent.get(url).set("Accept-Language", "en-US,en;q=0.9");
    if consent_cookie {
        // Cookie đồng ý của trang YouTube, tránh bị chuyển sang trang consent ở EU
        req = req.set("Cookie", "SOCS=CAI; CONSENT=YES+1");
    }
    let resp = req.call().map_err(err_text)?;
    resp.into_string().map_err(|e| format!("đọc dữ liệu lỗi: {e}"))
}

/// Cách 1: đọc ytInitialPlayerResponse trong trang video, lấy hlsManifestUrl.
fn own(page: &str, max_h: u32) -> Result<String, String> {
    let agent = agent();
    let html = fetch(&agent, page, true)?;

    let marker = "ytInitialPlayerResponse = ";
    let start = html
        .find(marker)
        .ok_or_else(|| "không thấy ytInitialPlayerResponse (trang consent hoặc không phải video)".to_string())?
        + marker.len();
    let player: Value = serde_json::Deserializer::from_str(&html[start..])
        .into_iter::<Value>()
        .next()
        .ok_or_else(|| "JSON rỗng".to_string())?
        .map_err(|e| format!("JSON lỗi: {e}"))?;

    let master = match player["streamingData"]["hlsManifestUrl"].as_str() {
        Some(u) => u.to_string(),
        None => {
            let status = player["playabilityStatus"]["status"].as_str().unwrap_or("?");
            let reason = player["playabilityStatus"]["reason"].as_str().unwrap_or("không rõ");
            return Err(format!(
                "không có hlsManifestUrl (status={status}, lý do: {reason}); có thể chưa live hoặc bị hạn chế"
            ));
        }
    };

    let chosen = match fetch(&agent, &master, false) {
        Ok(body) => hls::pick_variant(&body, max_h),
        Err(e) => {
            eprintln!("[resolve] không tải được master playlist: {e}");
            None
        }
    };
    Ok(chosen.unwrap_or(master))
}

fn run_for_url(cmd: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(cmd).args(args).output().map_err(|e| {
        if e.kind() == ErrorKind::NotFound {
            format!("{cmd} chưa được cài")
        } else {
            format!("{cmd}: {e}")
        }
    })?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        let last = err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("lỗi không rõ");
        return Err(format!("{cmd}: {last}"));
    }
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let found = stdout
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("http"))
        .map(String::from);
    found.ok_or_else(|| format!("{cmd}: không có URL trong kết quả"))
}

/// Cách 2
fn via_streamlink(page: &str, max_h: u32) -> Result<String, String> {
    let q = format!("{max_h}p,360p,worst");
    run_for_url("streamlink", &["--stream-url", page, q.as_str()])
}

/// Cách 3
fn via_ytdlp(page: &str, max_h: u32) -> Result<String, String> {
    let fmt = format!("best[height<={max_h}][vcodec^=avc1]/best[height<={max_h}]");
    run_for_url("yt-dlp", &["-g", "-f", fmt.as_str(), "--no-playlist", page])
}

pub fn resolve(target: &Target, max_h: u32) -> Result<String, String> {
    let page = page_url(target);
    let mut errors: Vec<String> = Vec::new();

    match own(&page, max_h) {
        Ok(u) => return Ok(u),
        Err(e) => {
            eprintln!("[resolve] đọc trang video: {e}");
            errors.push(e);
        }
    }
    match via_streamlink(&page, max_h) {
        Ok(u) => return Ok(u),
        Err(e) => {
            eprintln!("[resolve] streamlink: {e}");
            errors.push(e);
        }
    }
    match via_ytdlp(&page, max_h) {
        Ok(u) => Ok(u),
        Err(e) => {
            eprintln!("[resolve] yt-dlp: {e}");
            errors.push(e);
            Err(format!("mọi cách đều lỗi: {}", errors.join(" | ")))
        }
    }
}
