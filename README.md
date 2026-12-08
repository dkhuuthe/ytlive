# ytlive

Phát **một** YouTube live cố định trên Raspberry Pi Zero 2 W, chạy như service systemd ngay khi bật máy,
tự khởi động lại khi mất luồng, khi sắp hết RAM, hoặc theo chu kỳ để chống phình bộ nhớ.

## Hai backend

| | `mpv` (mặc định) | `webview` (thử nghiệm) |
|---|---|---|
| Cách phát | Lấy URL HLS H.264, mpv giải mã bằng phần cứng, xuất thẳng ra màn hình (DRM) | Player nhúng chính thức của YouTube trong WebKitGTK (chạy trong `cage`) |
| Độ nặng | Nhẹ | Nặng; có thể giật trên Zero 2 W (VP9/AV1 giải mã bằng phần mềm) |
| Độ ổn định | Có thể bị YouTube chặn/đổi cấu trúc; có dự phòng streamlink và yt-dlp | Đi đường chính thức, ít bị chặn hơn nhưng live tắt nhúng thì không phát được |
| Build | Dễ, cross-compile được | Cần GTK/WebKit; nên build trên Pi 64-bit mạnh hơn |



## Cấu trúc

```
Cargo.toml
src/main.rs          dòng lệnh: run | play | check
src/config.rs        đọc /etc/ytlive.conf
src/target.rs        phân tích link YouTube (video / kênh / trang khác)
src/hls.rs           chọn luồng H.264 theo chiều cao tối đa
src/resolve.rs       lấy URL luồng: tự đọc trang -> streamlink -> yt-dlp
src/play_mpv.rs      backend mpv
src/play_webview.rs  backend webview (feature "webview")
src/supervisor.rs    giám sát, backoff, khởi động lại theo RAM/thời gian
packaging/           install.sh, ytlive.service, ytlive-cage.service, ytlive.conf (mẫu)
```

## Build

Kiểm tra kiến trúc Pi: `uname -m` (`aarch64` = Pi OS 64-bit, `armv7l` = Pi OS 32-bit).
Dùng Rust mới qua rustup (không dùng bản `rustc` quá cũ của apt).

```bash
cargo test            # chạy trên máy dev: kiểm tra phần logic thuần
```

**Cross-compile từ máy khác (khuyên dùng, backend mpv):**

```bash
cargo install cross --locked          # cần Docker hoặc Podman
cross build --release --target aarch64-unknown-linux-gnu      # Pi OS 64-bit
# hoặc
cross build --release --target armv7-unknown-linux-gnueabihf  # Pi OS 32-bit
```

**Build ngay trên Pi** (rất chậm trên Zero 2 W, cần swap/zram): `cargo build --release -j1`.

**Backend webview** (build trên Pi 64-bit mạnh hơn, cùng kiến trúc với Pi đích):

```bash
sudo apt install build-essential pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev
cargo build --release --features webview
```

## Cài đặt trên Pi Zero 2 W

Copy binary và thư mục `packaging/` sang Pi:

```bash
scp target/aarch64-unknown-linux-gnu/release/ytlive pi@<ip>:~/
scp -r packaging pi@<ip>:~/
ssh pi@<ip>
cd ~/packaging
sudo ./install.sh install "https://www.youtube.com/watch?v=VIDEO_ID" mpv ~/ytlive
```

Script sẽ cài `mpv`, tạo người dùng hệ thống `ytlive`, chép binary vào `/usr/local/bin`, tạo `/etc/ytlive.conf`,
cài và bật `ytlive.service` (chạy khi khởi động). Với `webview`, script cài unit chạy trong `cage` trên tty1 và
tắt `getty@tty1`.

```bash
journalctl -u ytlive -f                 # xem log
sudo nano /etc/ytlive.conf              # đổi link hoặc tham số
sudo systemctl restart ytlive
sudo ./install.sh uninstall [--purge]   # gỡ
```

Nên cài thêm `streamlink` và `yt-dlp` bản mới (ví dụ `pipx install streamlink yt-dlp`, rồi đảm bảo chúng nằm trong
`PATH` của service) để làm đường dự phòng.

## Cấu hình (`/etc/ytlive.conf`)

| Khóa | Mặc định | Ý nghĩa |
|---|---|---|
| `URL` | bắt buộc | Link YouTube (watch?v=, youtu.be/, /live/ID, /channel/UC.../live, /@kênh/live chỉ cho mpv) |
| `BACKEND` | `mpv` | `mpv` hoặc `webview` |
| `MAX_HEIGHT` | `360` | Chiều cao tối đa 144..1080 |
| `RESTART_HOURS` | `12` | Khởi động lại player định kỳ (0 = tắt) |
| `MIN_AVAIL_MB` | `60` | Khởi động lại nếu RAM khả dụng thấp hơn mức này hơn 30 giây |
| `MPV_ARGS` | trống | Tham số thêm cho mpv (đặt sau mặc định nên ghi đè được) |

## Kiểm tra nhanh trước khi bật service

```bash
YTLIVE_CONFIG=/etc/ytlive.conf ytlive check
```

## Xử lý sự cố

- **`check` báo lỗi lấy luồng:** live có thể chưa bắt đầu, bị giới hạn, hoặc YouTube đổi trang. Cập nhật `yt-dlp`/`streamlink`.
  Log chỉ in tên máy chủ của luồng, không in URL đầy đủ.
- **mpv báo không mở được DRM/`/dev/dri`:** kiểm tra `id ytlive` có nhóm `video` và `render`; đảm bảo không có desktop đang chạy.
  Nếu vẫn lỗi quyền, thử tạm `User=root` trong unit để xác định nguyên nhân.
- **Giật:** giảm `MAX_HEIGHT`; kiểm tra `vcgencmd get_throttled` (khác `0x0` là sụt nguồn/quá nhiệt) và `top`.
- **Hết RAM:** xem dòng `[supervisor] ... RAM khả dụng` trong log; giảm `RESTART_HOURS`, bật zram, dùng bản Pi OS Lite.
  Giới hạn RAM trong unit (`MemoryHigh/MemoryMax`) cần cgroup memory: kiểm tra `cat /sys/fs/cgroup/cgroup.controllers`
  có chữ `memory`; nếu không, thêm `cgroup_enable=memory cgroup_memory=1` vào `/boot/firmware/cmdline.txt` (cùng một dòng) rồi khởi động lại.
- **webview báo lỗi 153 hoặc không tải:** player yêu cầu Referer hợp lệ; mã dùng máy chủ cục bộ để cung cấp, nhưng chưa kiểm chứng
  với mọi phiên bản WebKitGTK. Live tắt nhúng cũng gây lỗi này.
- **Cấu hình sai:** chương trình thoát với mã 2 và systemd không tự lặp lại; sửa file rồi `systemctl restart ytlive`.
- **Giảm tải hiển thị:** đặt `--drm-mode=1280x720` (hoặc thấp hơn nếu màn hình hỗ trợ), và thêm `--sws-fast=yes --sws-scaler=fast-bilinear` vào `MPV_ARGS`. Hai tùy chọn sau làm phóng hình rẻ hơn, đổi lại hình kém mượt về chất lượng.
- **Thử độ phân giải thấp hơn:** đặt `MAX_HEIGHT=240` rồi `sudo systemctl restart ytlive`. Nếu vẫn giật y như cũ thì decode không phải điểm nghẽn, mà là phóng hình hoặc mạng.
- **Thử đường GPU (thử nghiệm, có thể không chạy trên Zero 2W):** thay `--vo=drm` bằng `--vo=gpu --gpu-context=drm` trong `MPV_ARGS`. Nếu mpv báo lỗi khởi tạo hoặc chậm hơn thì quay lại cấu hình cũ.
- **Nguồn và mạng:** dùng nguồn 5V/2.5A trở lên với cáp ngắn tốt, đặt Pi gần router hoặc dùng adapter Ethernet USB.

## Bảo mật

- Service chạy bằng người dùng riêng `ytlive` (không phải root), có `NoNewPrivileges`, `PrivateTmp`, `ProtectSystem`, `ProtectHome`.
- Chỉ chấp nhận link YouTube trong cấu hình.
- Backend webview: máy chủ cục bộ chỉ lắng nghe `127.0.0.1` cổng ngẫu nhiên; điều hướng bị giới hạn trong YouTube.
- Giữ `mpv`, `libwebkit2gtk`, `yt-dlp` luôn cập nhật.
