//! Backend webview (tùy chọn, build với --features webview): hiển thị player nhúng chính thức của YouTube
//! trong WebKitGTK. Trình duyệt thật tự lo phần xác thực nên không cần xử lý token.
//!
//! YouTube yêu cầu người nhúng gửi HTTP Referer, nên trang chứa iframe được phục vụ từ một
//! máy chủ HTTP nhỏ trên 127.0.0.1 (cổng ngẫu nhiên) với Referrer-Policy phù hợp.

use crate::{
    config::Config,
    target::{self, Target},
};
use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
    time::Duration,
};
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    platform::unix::WindowExtUnix,
    window::{Fullscreen, WindowBuilder},
};
use wry::{WebViewBuilder, WebViewBuilderExtUnix};

fn embed_url(t: &Target, port: u16) -> Result<String, String> {
    let params = format!(
        "autoplay=1&mute=1&playsinline=1&rel=0&controls=0&origin=http://127.0.0.1:{port}"
    );
    match t {
        Target::Video(id) => Ok(format!("https://www.youtube.com/embed/{id}?{params}")),
        Target::Channel(c) => Ok(format!(
            "https://www.youtube.com/embed/live_stream?channel={c}&{params}"
        )),
        Target::Page(_) => Err(
            "BACKEND=webview cần URL dạng watch?v=ID, youtu.be/ID hoặc /channel/UC.../live".to_string(),
        ),
    }
}

/// Trang chứa iframe. Khung player có kích thước nhỏ cố định (w x h) rồi được phóng lên vừa màn hình
/// bằng CSS; YouTube tự chọn chất lượng theo kích thước player nên thường sẽ chọn thấp hơn.
fn page_html(src: &str, w: u32, h: u32) -> String {
    let src = src.replace('&', "&amp;");
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8">
<meta name="referrer" content="strict-origin-when-cross-origin">
<style>
html,body{{margin:0;height:100%;background:#000;overflow:hidden}}
#f{{position:absolute;left:50%;top:50%;width:{w}px;height:{h}px;border:0;transform-origin:center center}}
</style></head><body>
<iframe id="f" src="{src}" allow="autoplay; encrypted-media; picture-in-picture; fullscreen" referrerpolicy="strict-origin-when-cross-origin" allowfullscreen></iframe>
<script>
(function(){{
  var W={w},H={h},f=document.getElementById('f');
  function fit(){{
    var s=Math.min(window.innerWidth/W,window.innerHeight/H);
    f.style.transform='translate(-50%,-50%) scale('+s+')';
  }}
  window.addEventListener('resize',fit);
  fit();
}})();
</script></body></html>"#
    )
}

fn serve(listener: TcpListener, html: String) {
    for stream in listener.incoming() {
        let mut s = match stream {
            Ok(s) => s,
            Err(_) => continue,
        };
        let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
        let mut buf = [0u8; 2048];
        let _ = s.read(&mut buf);
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nReferrer-Policy: strict-origin-when-cross-origin\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            html.len()
        );
        let _ = s.write_all(head.as_bytes());
        let _ = s.write_all(html.as_bytes());
    }
}

pub fn run(cfg: &Config) -> Result<(), String> {
    let t = target::parse(&cfg.url);
    // Cổng ngẫu nhiên, chỉ lắng nghe trên loopback
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|e| format!("không mở được cổng cục bộ: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();

    let src = embed_url(&t, port)?;
    // Khuyến nghị của YouTube: player tối thiểu 480x270
    let h = cfg.max_height.max(270);
    let w = h * 16 / 9;
    let html = page_html(&src, w, h);
    thread::spawn(move || serve(listener, html));

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("ytlive")
        .with_fullscreen(Some(Fullscreen::Borderless(None)))
        .build(&event_loop)
        .map_err(|e| format!("không tạo được cửa sổ: {e}"))?;

    let local = format!("http://127.0.0.1:{port}");
    let webview = WebViewBuilder::new()
        .with_url(format!("{local}/"))
        // Chỉ cho điều hướng tới trang cục bộ và YouTube. Nếu player không tải được,
        // có thể cần nới danh sách này (tài nguyên phụ của Google).
        .with_navigation_handler(move |url: String| {
            url.starts_with(&local)
                || url.starts_with("https://www.youtube.com/")
                || url.starts_with("https://www.youtube-nocookie.com/")
        })
        .build_gtk(window.gtk_window())
        .map_err(|e| format!("không tạo được webview: {e}"))?;

    eprintln!("[webview] đang phát (khung {w}x{h}, phóng vừa màn hình)");
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let _keep_alive = (&webview, &window);
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    })
}
