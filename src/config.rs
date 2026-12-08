//! Đọc file cấu hình dạng KHÓA=GIÁ_TRỊ (không cần thư viện ngoài).

use std::{fs, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Mpv,
    WebView,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub url: String,
    pub backend: Backend,
    pub max_height: u32,
    /// 0 = không khởi động lại định kỳ
    pub restart_hours: u64,
    pub min_avail_mb: u64,
    pub mpv_args: Vec<String>,
}

/// Chỉ chấp nhận link YouTube, tránh cấu hình nhầm sang địa chỉ khác.
const ALLOWED_PREFIXES: [&str; 4] = [
    "https://www.youtube.com/",
    "https://youtube.com/",
    "https://m.youtube.com/",
    "https://youtu.be/",
];

impl Config {
    pub fn load(path: &Path) -> Result<Config, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("không đọc được {}: {e}", path.display()))?;
        Config::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Config, String> {
        let mut url: Option<String> = None;
        let mut backend = Backend::Mpv;
        let mut max_height: u32 = 360;
        let mut restart_hours: u64 = 12;
        let mut min_avail_mb: u64 = 60;
        let mut mpv_args: Vec<String> = Vec::new();

        for (i, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| format!("dòng {}: thiếu dấu '='", i + 1))?;
            let key = key.trim();
            let value = unquote(value.trim());
            match key {
                "URL" => url = Some(value.to_string()),
                "BACKEND" => {
                    backend = match value {
                        "mpv" => Backend::Mpv,
                        "webview" => Backend::WebView,
                        other => {
                            return Err(format!("BACKEND không hợp lệ: '{other}' (mpv hoặc webview)"))
                        }
                    };
                }
                "MAX_HEIGHT" => max_height = parse_num(key, value)?,
                "RESTART_HOURS" => restart_hours = parse_num(key, value)?,
                "MIN_AVAIL_MB" => min_avail_mb = parse_num(key, value)?,
                "MPV_ARGS" => {
                    mpv_args = value.split_whitespace().map(String::from).collect();
                }
                other => return Err(format!("dòng {}: khóa không hợp lệ '{other}'", i + 1)),
            }
        }

        let url = url.ok_or_else(|| "thiếu dòng URL=".to_string())?;
        if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err("URL chứa khoảng trắng hoặc ký tự điều khiển".to_string());
        }
        if !ALLOWED_PREFIXES.iter().any(|p| url.starts_with(p)) {
            return Err(format!(
                "URL phải bắt đầu bằng một trong: {}",
                ALLOWED_PREFIXES.join(", ")
            ));
        }
        if !(144..=1080).contains(&max_height) {
            return Err("MAX_HEIGHT phải nằm trong khoảng 144..1080".to_string());
        }

        Ok(Config {
            url,
            backend,
            max_height,
            restart_hours,
            min_avail_mb,
            mpv_args,
        })
    }
}

fn unquote(v: &str) -> &str {
    let b = v.as_bytes();
    if b.len() >= 2
        && ((b[0] == b'"' && b[b.len() - 1] == b'"') || (b[0] == b'\'' && b[b.len() - 1] == b'\''))
    {
        &v[1..v.len() - 1]
    } else {
        v
    }
}

fn parse_num<T: std::str::FromStr>(key: &str, value: &str) -> Result<T, String> {
    value
        .parse::<T>()
        .map_err(|_| format!("{key}: giá trị '{value}' không phải số hợp lệ"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "URL=https://www.youtube.com/watch?v=dQw4w9WgXcQ\n";

    #[test]
    fn defaults() {
        let c = Config::parse(URL).unwrap();
        assert_eq!(c.backend, Backend::Mpv);
        assert_eq!(c.max_height, 360);
        assert_eq!(c.restart_hours, 12);
        assert_eq!(c.min_avail_mb, 60);
        assert!(c.mpv_args.is_empty());
    }

    #[test]
    fn full_config() {
        let text = format!(
            "# ghi chú\n{URL}BACKEND=webview\nMAX_HEIGHT=480\nRESTART_HOURS=0\nMIN_AVAIL_MB=80\nMPV_ARGS=--volume=50 --mute=no\n"
        );
        let c = Config::parse(&text).unwrap();
        assert_eq!(c.backend, Backend::WebView);
        assert_eq!(c.max_height, 480);
        assert_eq!(c.restart_hours, 0);
        assert_eq!(c.min_avail_mb, 80);
        assert_eq!(c.mpv_args, vec!["--volume=50", "--mute=no"]);
    }

    #[test]
    fn quoted_url() {
        let c = Config::parse("URL=\"https://youtu.be/dQw4w9WgXcQ\"").unwrap();
        assert_eq!(c.url, "https://youtu.be/dQw4w9WgXcQ");
    }

    #[test]
    fn rejects_bad_input() {
        assert!(Config::parse("").is_err());
        assert!(Config::parse("URL=http://www.youtube.com/watch?v=dQw4w9WgXcQ").is_err());
        assert!(Config::parse("URL=https://example.com/x").is_err());
        assert!(Config::parse(&format!("{URL}FOO=1")).is_err());
        assert!(Config::parse(&format!("{URL}MAX_HEIGHT=abc")).is_err());
        assert!(Config::parse(&format!("{URL}MAX_HEIGHT=4000")).is_err());
        assert!(Config::parse(&format!("{URL}BACKEND=vlc")).is_err());
        assert!(Config::parse("URL=https://youtu.be/a b").is_err());
    }
}
