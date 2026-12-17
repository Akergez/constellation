# Constellation

![Управление подсветкой Skydimo в Constellation](docs/constellation.png)

Linux, Rust + [Fiber](https://github.com/Akergez/gpui-mobile-components). Луч захватывает экран и отдаёт уменьшенные кадры без кодирования. Constellation рассчитывает цвета 96 зон на CPU, сглаживает их и управляет Skydimo. HyperHDR не требуется. Раскладка `src/layout.json` встраивается при сборке. [Протокол Skydimo](https://github.com/awawa-dev/HyperHDR/blob/master/sources/led-drivers/serial/DriverSerialSkydimo.cpp): Ada, 00 00 60 (hex), 96 цветов RGB.

## Сборка

Все команды из директории `constellation/`. На Bazzite с настроенным контейнером:

```sh
distrobox enter starshell-build -- make build
make test
distrobox enter starshell-build -- make test-helper
```

На обычной системе `make build` (или `make build PROFILE=release`). При первой сборке Git скачивает [закреплённый коммит форка Луча](https://github.com/Akergez/luch-linux/tree/38959e96086e2555ba577df034ae383b8ac73542) с поддержкой RAW NV12 и Wireless Monitor. Для офлайн-сборки задайте `LUCH_SRC` с путём к локальному репозиторию, содержащему этот коммит. Нужны Python 3.12+, Git, make, Rust, зависимости GPUI, C-компилятор, pkg-config и заголовки libdrm, EGL, GLES, libavcodec, libavutil, libva. Проверяйте совместимость динамических библиотек хоста и контейнера. Папку можно переносить без `target/`. Сборка GUI отдельно: `make gui`. Подробности в `capture/README.md`.

## Первый запуск на хосте

```sh
sh capture/install.sh
./target/debug/constellation
```

Для уже собранного Луча с обоими патчами вместо стандартной команды используйте `sh capture/install.sh ~/.local/bin/luch-kms`.

Установщик вызывает sudo, копирует только выделенный хелпер Луча и два системных unit-файла, запускает сокет до перезагрузки. Не запускайте GUI от root. После перезагрузки: `sudo systemctl start constellation-kms.socket`. После переноса каталога установленная служба продолжит работать. Она не использует системную установку Луча и не меняет её.

**Граница доступа:** пока сокет работает, любой процесс вашего UID может запросить изображение первого активного экрана в обход портала Wayland, в том числе при блокировке или смене пользовательской сессии. Проверки активной сессии нет. Хелпер получает широкую CAP_SYS_ADMIN только от systemd. Для прекращения доступа остановите и сокет, и работающие экземпляры:

```sh
sudo systemctl stop constellation-kms.socket 'constellation-kms@*.service'
```

Включите захват, проверьте FPS и предпросмотр. До включения ленты закройте HyperHDR. Порт по умолчанию `/dev/serial/by-id/usb-1a86_USB_Serial-if00-port0`; для замены: `CONSTELLATION_PORT=/dev/ttyUSB0 ./target/debug/constellation`. Нужны права на порт. Передача означает успешную запись в TTY, не подтверждение светодиодов. Настройки: `$XDG_CONFIG_HOME/constellation/settings.json` (по умолчанию `~/.config`).

Диагностика: `systemctl status constellation-kms.socket`, `journalctl -b -u 'constellation-kms@*.service'`. Если видна ошибка EGL/DRM, проверьте драйвер хоста и журнал SELinux. Для удаления после остановки:

```sh
sudo rm /etc/systemd/system/constellation-kms.socket /etc/systemd/system/constellation-kms@.service /usr/local/libexec/constellation/luch-kms
sudo systemctl daemon-reload
```

Flatpak пока не собран. Хелпер должен оставаться на хосте; для песочницы ещё нужно предоставить доступ к сокету и отдельно решить доступ к USB Serial.
