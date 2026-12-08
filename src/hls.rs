//! Đọc master playlist HLS và chọn luồng H.264 phù hợp (để dùng giải mã phần cứng).

/// Lấy chiều cao từ thuộc tính RESOLUTION=WxH trong một dòng #EXT-X-STREAM-INF.
fn resolution_height(attrs: &str) -> Option<u32> {
    let after = attrs.split("RESOLUTION=").nth(1)?;
    let res = after.split(',').next()?;
    let (_, h) = res.split_once('x')?;
    h.trim().parse().ok()
}

/// Chọn variant H.264 (avc1) có chiều cao lớn nhất nhưng không vượt `max_h`.
/// Nếu mọi variant đều cao hơn `max_h` thì lấy variant thấp nhất.
/// Trả về None nếu không có variant avc1 nào.
pub fn pick_variant(master: &str, max_h: u32) -> Option<String> {
    let mut variants: Vec<(u32, String)> = Vec::new();
    let mut lines = master.lines();
    while let Some(line) = lines.next() {
        if !line.starts_with("#EXT-X-STREAM-INF:") || !line.contains("avc1") {
            continue;
        }
        let uri = match lines.next() {
            Some(u) => u.trim(),
            None => break,
        };
        if uri.is_empty() || uri.starts_with('#') {
            continue;
        }
        if let Some(h) = resolution_height(line) {
            variants.push((h, uri.to_string()));
        }
    }

    let best = variants
        .iter()
        .filter(|v| v.0 <= max_h)
        .max_by_key(|v| v.0)
        .or_else(|| variants.iter().min_by_key(|v| v.0));
    best.map(|v| v.1.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MASTER: &str = "#EXTM3U
#EXT-X-STREAM-INF:BANDWIDTH=300000,CODECS=\"avc1.4d400c,mp4a.40.5\",RESOLUTION=256x144,FRAME-RATE=30
https://example.com/144.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=700000,CODECS=\"avc1.4d401e,mp4a.40.2\",RESOLUTION=640x360,FRAME-RATE=30
https://example.com/360.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=1500000,CODECS=\"avc1.4d401f,mp4a.40.2\",RESOLUTION=1280x720,FRAME-RATE=30
https://example.com/720.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=900000,CODECS=\"vp09.00.30.08,mp4a.40.2\",RESOLUTION=1280x720
https://example.com/vp9.m3u8
";

    #[test]
    fn picks_best_not_above_max() {
        assert_eq!(pick_variant(MASTER, 360).unwrap(), "https://example.com/360.m3u8");
        assert_eq!(pick_variant(MASTER, 480).unwrap(), "https://example.com/360.m3u8");
        assert_eq!(pick_variant(MASTER, 1080).unwrap(), "https://example.com/720.m3u8");
    }

    #[test]
    fn falls_back_to_lowest() {
        assert_eq!(pick_variant(MASTER, 100).unwrap(), "https://example.com/144.m3u8");
    }

    #[test]
    fn none_without_avc1() {
        let m = "#EXTM3U\n#EXT-X-STREAM-INF:CODECS=\"vp09.00.30.08\",RESOLUTION=640x360\nhttps://x/y.m3u8\n";
        assert!(pick_variant(m, 360).is_none());
    }
}
