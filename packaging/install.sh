#!/usr/bin/env bash
# Cài ytlive thành service systemd chạy khi khởi động máy.
#   sudo ./install.sh install "<link YouTube>" [mpv|webview] [đường_dẫn_binary]
#   sudo ./install.sh uninstall [--purge]
# Đặt SKIP_APT=1 để bỏ qua bước cài gói bằng apt.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

die() { echo "Lỗi: $*" >&2; exit 1; }

usage() {
  cat <<'EOF'
Cách dùng:
  sudo ./install.sh install "<link YouTube>" [mpv|webview] [đường_dẫn_binary]
  sudo ./install.sh uninstall [--purge]
EOF
}

do_install() {
  local url="${1:-}" backend="${2:-mpv}" bin="${3:-}"
  [ -n "$url" ] || { usage; exit 1; }

  case "$url" in
    https://www.youtube.com/*|https://youtube.com/*|https://m.youtube.com/*|https://youtu.be/*) ;;
    *) die "link phải bắt đầu bằng https://www.youtube.com/ hoặc https://youtu.be/" ;;
  esac
  case "$backend" in
    mpv|webview) ;;
    *) die "backend phải là mpv hoặc webview" ;;
  esac

  if [ -z "$bin" ]; then
    local c
    for c in "$HERE/ytlive" "$HERE/../ytlive" "$HERE/../target/release/ytlive"; do
      if [ -x "$c" ]; then bin="$c"; break; fi
    done
  fi
  if [ -z "$bin" ] || [ ! -x "$bin" ]; then
    die "không tìm thấy binary ytlive; truyền đường dẫn làm tham số thứ 3"
  fi

  if [ "${SKIP_APT:-0}" != "1" ]; then
    apt-get update
    if [ "$backend" = "mpv" ]; then
      apt-get install -y mpv ca-certificates
    else
      apt-get install -y cage ca-certificates libwebkit2gtk-4.1-0 libgtk-3-0 \
        gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav gstreamer1.0-gl
    fi
  fi

  if ! id ytlive >/dev/null 2>&1; then
    useradd --system --no-create-home --home-dir /var/lib/ytlive \
      --shell /usr/sbin/nologin ytlive
  fi
  local g
  for g in video render audio; do
    if getent group "$g" >/dev/null 2>&1; then usermod -aG "$g" ytlive; fi
  done

  install -m 0755 "$bin" /usr/local/bin/ytlive

  if [ -e /etc/ytlive.conf ]; then
    echo "Đã có /etc/ytlive.conf, giữ nguyên (sửa URL trong file đó nếu cần)."
  else
    cat > /etc/ytlive.conf <<EOF
# Cấu hình ytlive. Xem /usr/local/share/ytlive/ytlive.conf để biết ý nghĩa từng dòng.
URL=${url}
BACKEND=${backend}
MAX_HEIGHT=360
RESTART_HOURS=12
MIN_AVAIL_MB=60
MPV_ARGS=
EOF
    chmod 0644 /etc/ytlive.conf
  fi
  install -D -m 0644 "$HERE/ytlive.conf" /usr/local/share/ytlive/ytlive.conf

  local unit="ytlive.service"
  if [ "$backend" = "webview" ]; then
    unit="ytlive-cage.service"
    systemctl disable getty@tty1.service >/dev/null 2>&1 || true
  fi
  install -m 0644 "$HERE/$unit" /etc/systemd/system/ytlive.service

  echo "Kiểm tra cấu hình và thử lấy luồng (không bắt buộc thành công ngay)..."
  runuser -u ytlive -- env YTLIVE_CONFIG=/etc/ytlive.conf /usr/local/bin/ytlive check \
    || echo "Cảnh báo: bước kiểm tra lỗi. Xem README mục 'Xử lý sự cố'."

  systemctl daemon-reload
  systemctl enable --now ytlive.service

  echo
  echo "Đã cài xong. Xem log:  journalctl -u ytlive -f"
  echo "Đổi link/cấu hình:     sudo nano /etc/ytlive.conf && sudo systemctl restart ytlive"
}

do_uninstall() {
  systemctl disable --now ytlive.service >/dev/null 2>&1 || true
  rm -f /etc/systemd/system/ytlive.service /usr/local/bin/ytlive
  rm -rf /usr/local/share/ytlive
  systemctl daemon-reload
  systemctl enable getty@tty1.service >/dev/null 2>&1 || true
  if [ "${1:-}" = "--purge" ]; then
    rm -f /etc/ytlive.conf
    rm -rf /var/lib/ytlive
    userdel ytlive >/dev/null 2>&1 || true
    echo "Đã gỡ và xóa cấu hình, người dùng ytlive."
  else
    echo "Đã gỡ. Giữ lại /etc/ytlive.conf và người dùng ytlive (dùng --purge để xóa)."
  fi
}

[ "$(id -u)" -eq 0 ] || die "cần chạy bằng sudo hoặc root"

case "${1:-}" in
  install)   shift; do_install "$@" ;;
  uninstall) shift; do_uninstall "$@" ;;
  *) usage; exit 1 ;;
esac
