# deepcool-display-control

Вывод температуры процессора (а также загрузки CPU/RAM, частоты CPU и температуры GPU)
на LCD-экран СЖО **DeepCool MYSTIQUE 240/360** под Linux.

Программа общается с помпой напрямую по USB (`3633:0009`) по протоколу,
реверс-инженеренному из Windows-софта DeepCreative.

Работа с устройством (`src/infrastructure/mystique*.rs`) основана на
[qt-deepcool](https://github.com/mymymy1303/qt-deepcool) (MIT License,
текст лицензии в [THIRD_PARTY_LICENSES](THIRD_PARTY_LICENSES)).

## Откуда берутся данные

- **Температура CPU** — hwmon: `k10temp`/`zenpower` (AMD, Tctl) или `coretemp` (Intel, Package id 0)
- **Загрузка CPU** — `/proc/stat`
- **RAM** — `/proc/meminfo` (MemTotal − MemAvailable)
- **Частота CPU** — максимум `scaling_cur_freq` по ядрам
- **Температура GPU** — hwmon `amdgpu`/`nouveau`/`radeon`, иначе `nvidia-smi` (если есть)

## Установка из пакета

Нужна Ubuntu 26.04 или новее. Скачай `deepcool-display-control_*.deb` со
[страницы релизов](https://github.com/nihilmagnum/deepcool-display-control/releases) и установи:

```sh
sudo apt install ./deepcool-display-control_*.deb
```

Пакет ставит бинарник в `/usr/bin`, udev-правило и systemd-сервис, сразу запускает сервис
и включает автозапуск при загрузке. Опции (поворот, интервал) задаются через
`sudo systemctl edit deepcool-display`:

```ini
[Service]
ExecStart=
ExecStart=/usr/bin/deepcool-display --rotation 90
```

Пакет `.deb` собирается командой `cargo deb` (нужен `cargo install cargo-deb`), готовый файл
появляется в `target/debian/`. При теге `v*` пакет собирает GitHub Actions и прикладывает его к релизу.

## Установка из исходников одной командой

Нужны `cargo` и заголовки libusb (`libusb-1.0-0-dev` в Debian/Ubuntu, `libusb` в Arch):

```sh
sudo ./install.sh                  # или с опциями: sudo ./install.sh --rotation 90
```

Скрипт собирает бинарник, ставит его в `/usr/local/bin`, добавляет udev-правило
и systemd-сервис, сразу запускает его и включает автозапуск при загрузке.
Переданные опции (поворот, интервал) прописываются в сервис.

Проверка: `systemctl status deepcool-display`, логи: `journalctl -u deepcool-display -f`.

Удаление: `sudo ./install.sh uninstall`.

## Ручная сборка

```sh
cargo build --release
```

Бинарник: `target/release/deepcool-display`.

## Запуск

```sh
sudo ./target/release/deepcool-display          # разово, от root
./target/release/deepcool-display --help        # справка
```

Опции:

| Опция | Описание |
|---|---|
| `-i, --interval <сек>` | интервал обновления, по умолчанию 1 с |
| `-r, --rotation <град>` | поворот экрана: 0, 90, 180, 270 |
| `-v, --verbose` | печатать метрики в терминал |

## Доступ без root (udev)

```sh
sudo cp data/99-deepcool-mystique.rules /etc/udev/rules.d/
sudo udevadm control --reload && sudo udevadm trigger
```

После переподключения устройства (или перезагрузки) программа работает без `sudo`.

## Автозапуск (systemd)

```sh
cargo build --release
sudo cp target/release/deepcool-display /usr/local/bin/
sed 's|/usr/bin/|/usr/local/bin/|' data/deepcool-display.service | sudo tee /etc/systemd/system/deepcool-display.service >/dev/null
sudo systemctl daemon-reload
sudo systemctl enable --now deepcool-display
```

## Особенности

- После холодного старта ПК устройство показывает логотип и игнорирует данные —
  программа при каждом запуске шлёт init-последовательность, переводящую экран
  в режим Machine Info (это безопасно и при тёплом старте).
- При ошибке USB (отключение, сон) программа сама переподключается и
  заново инициализирует экран.
- Пороговые цвета LED-кольца (зелёный/жёлтый/красный) зашиты в прошивку помпы
  и зависят от переданной температуры.
