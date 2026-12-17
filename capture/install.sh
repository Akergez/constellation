#!/bin/sh
# Run as the desktop user, outside the build container.
set -eu
if [ "$(id -u)" = 0 ] || [ -f /run/.containerenv ]; then
    echo 'Запустите на хосте от обычного пользователя, без sudo перед скриптом.' >&2
    exit 1
fi
bin=target/luch/release/luch-kms
if [ "$#" -eq 1 ]; then bin="$1"; fi
[ -x "$bin" ] || { echo 'Сначала выполните make helper' >&2; exit 1; }
"$bin" --help | grep -q raw-nv12 || { echo 'Нужна сборка Луча с RAW NV12' >&2; exit 1; }
# Only systemd grants the capability. No file capabilities or root GUI.
tmp=$(mktemp)
trap 'rm -f "$tmp"' EXIT
cat capture/constellation-kms.socket > "$tmp"
printf 'SocketUser=%s\n' "$(id -u)" >> "$tmp"
sudo install -D -o root -g root -m 0755 "$bin" /usr/local/libexec/constellation/luch-kms
sudo install -o root -g root -m 0644 capture/constellation-kms@.service /etc/systemd/system/
sudo install -o root -g root -m 0644 "$tmp" /etc/systemd/system/constellation-kms.socket
sudo systemctl daemon-reload
sudo systemctl restart constellation-kms.socket
