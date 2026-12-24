# Constellation

![Skydimo LED strip controls in Constellation](docs/constellation.png)

Linux, Rust + [Fiber](https://github.com/Akergez/gpui-mobile-components). Штатный [Луч](https://github.com/Luch-stream/luch-linux) захватывает экран и отдаёт уменьшенный поток H.264. Constellation декодирует кадры, рассчитывает цвета зон по краям экрана (по умолчанию 31/31/17/17 = 96 светодиодов, настраивается во вкладке Strip), сглаживает их и управляет Skydimo. HyperHDR не требуется. [Протокол Skydimo](https://github.com/awawa-dev/HyperHDR/blob/master/sources/led-drivers/serial/DriverSerialSkydimo.cpp): Ada, 00 00 `<N>` (hex), N цветов RGB.

## Сборка

Нужны Rust, FFmpeg (`libavcodec`, `libavutil`) и системные зависимости GPUI. Сборка Constellation не скачивает и не устанавливает Луч. На обычной системе выполните `cargo build --locked` (или с `--release`). На Bazzite с настроенным контейнером:

```sh
distrobox enter starshell-build -- cargo build --locked
distrobox enter starshell-build -- cargo test --locked --no-default-features --lib
```

## Захват через Луч

Установите официальный [Луч для Linux](https://github.com/Luch-stream/luch-linux) и разрешите быстрый режим в самом Луче. Включение захвата запускает один процесс `luch-kms`, выключение завершает его. Демон `luchd`, отдельный сокет и служба Constellation не нужны.

Приоритет выбора: переменная `LUCH_KMS`, `/usr/local/libexec/luch/luch-kms`, `/var/lib/luch-kms/luch-kms`, затем `luch-kms` из `PATH`. Указанный путь должен вести на исполняемый файл без дополнительных аргументов. Пример запуска из каталога проекта:

```sh
./target/debug/constellation
```

Луч передаёт поток H.264 256×144 до 30 кадров/с через stdout (по умолчанию с аппаратным кодированием GPU). При отказе в доступе к framebuffer проверьте разрешение быстрого режима у **выбранной** копии Луча. Чтение KMS обходит портал Wayland. Не запускайте GUI от root и не выдавайте CAP_SYS_ADMIN пользовательскому бинарнику.

Включите захват, проверьте FPS и предпросмотр. До включения ленты закройте HyperHDR. Порт по умолчанию `/dev/serial/by-id/usb-1a86_USB_Serial-if00-port0`; для замены: `CONSTELLATION_PORT=/dev/ttyUSB0 ./target/debug/constellation`. Нужны права на порт. Передача означает успешную запись в TTY, не подтверждение светодиодов. Настройки: `$XDG_CONFIG_HOME/constellation/settings.json` (по умолчанию `~/.config`).

## Удаление старой службы Constellation

Только если ранее использовали `capture/install.sh`: старые юниты больше не используются. Закройте прежнюю версию приложения и выполните на хосте:

```sh
sudo systemctl stop constellation-kms.socket 'constellation-kms@*.service'
sudo systemctl disable constellation-kms.socket
sudo rm -f /etc/systemd/system/constellation-kms.socket /etc/systemd/system/constellation-kms@.service /usr/local/libexec/constellation/luch-kms
sudo systemctl daemon-reload
```
