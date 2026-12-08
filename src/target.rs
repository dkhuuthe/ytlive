//! Phân tích link YouTube thành video, kênh (live hiện tại) hoặc trang bất kỳ.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// ID video 11 ký tự
    Video(String),
    /// ID kênh dạng UCxxxxxxxxxxxxxxxxxxxxxx (phát live hiện tại của kênh)
    Channel(String),
    /// Link khác (ví dụ /@tên_kênh/live); chỉ backend mpv dùng được
    Page(String),
}

fn id_chars(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn valid_video_id(s: &str) -> bool {
    s.len() == 11 && id_chars(s)
}

fn valid_channel_id(s: &str) -> bool {
    s.len() == 24 && s.starts_with("UC") && id_chars(s)
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        if k == key {
            Some(v)
        } else {
            None
        }
    })
}

pub fn parse(url: &str) -> Target {
    let rest = url.strip_prefix("https://").unwrap_or(url);
    let (host, path_query) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_ascii_lowercase();
    let path_query = path_query.split('#').next().unwrap_or("");
    let (path, query) = path_query.split_once('?').unwrap_or((path_query, ""));
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

    if host == "youtu.be" {
        if let Some(id) = segs.first() {
            if valid_video_id(id) {
                return Target::Video((*id).to_string());
            }
        }
    } else {
        match segs.as_slice() {
            ["embed", "live_stream"] => {
                if let Some(ch) = query_param(query, "channel") {
                    if valid_channel_id(ch) {
                        return Target::Channel(ch.to_string());
                    }
                }
            }
            ["watch"] => {
                if let Some(id) = query_param(query, "v") {
                    if valid_video_id(id) {
                        return Target::Video(id.to_string());
                    }
                }
            }
            ["live", id] | ["embed", id] | ["shorts", id] if valid_video_id(id) => {
                return Target::Video((*id).to_string());
            }
            ["channel", ch, ..] if valid_channel_id(ch) => {
                return Target::Channel((*ch).to_string());
            }
            _ => {}
        }
    }
    Target::Page(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const VID: &str = "dQw4w9WgXcQ";
    const CH: &str = "UCabcdefghijklmnopqrstuv";

    #[test]
    fn video_forms() {
        let want = Target::Video(VID.to_string());
        assert_eq!(parse(&format!("https://www.youtube.com/watch?v={VID}")), want);
        assert_eq!(parse(&format!("https://www.youtube.com/watch?v={VID}&t=10")), want);
        assert_eq!(parse(&format!("https://youtu.be/{VID}?si=abc")), want);
        assert_eq!(parse(&format!("https://www.youtube.com/live/{VID}")), want);
        assert_eq!(parse(&format!("https://www.youtube.com/embed/{VID}")), want);
    }

    #[test]
    fn channel_forms() {
        let want = Target::Channel(CH.to_string());
        assert_eq!(parse(&format!("https://www.youtube.com/channel/{CH}/live")), want);
        assert_eq!(parse(&format!("https://www.youtube.com/channel/{CH}")), want);
        assert_eq!(
            parse(&format!("https://www.youtube.com/embed/live_stream?channel={CH}")),
            want
        );
    }

    #[test]
    fn other_pages() {
        let u = "https://www.youtube.com/@somechannel/live";
        assert_eq!(parse(u), Target::Page(u.to_string()));
        let bad = "https://www.youtube.com/watch?v=short";
        assert_eq!(parse(bad), Target::Page(bad.to_string()));
    }
}
