# deepcool-display-control

Вывод температуры процессора (а также загрузки CPU/RAM, частоты CPU и температуры GPU)
на LCD-экран СЖО **DeepCool MYSTIQUE 240/360** под Linux.

Работает как приложение со значком в панели: окно показывает связь с экраном, текущие показания
и настройки (поворот экрана, интервал обновления). Для работы без графики и до входа в систему
есть режим `--headless`, в котором программа запускается systemd-сервисом.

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
- **Температура GPU** — hwmon `amdgpu`/`nouveau`/`radeon`, иначе первая видеокарта NVIDIA
  через `nvidia-smi`. Для фонового опроса нужна утилита `timeout` из `coreutils`.
  Она ограничивает каждый запрос двумя секундами.

Если датчик недоступен, приложение повторяет поиск и показывает пропуск в окне и консоли.
На LCD для отсутствующих значений передаются нули. Остальные показания обновляются как обычно.

## Установка из пакета

Нужна Ubuntu 26.04 или новее. Скачай `deepcool-display-control_*.deb` со
[страницы релизов](https://github.com/nihilmagnum/deepcool-display-control/releases) и установи:

```sh
sudo apt install ./deepcool-display-control_*.deb
```

DeepCool Display появится в списке приложений. Пункт «Запускать при входе» в меню значка
включает автозапуск.

Вместо приложения можно включить сервис без графики: он ведёт экран с момента загрузки.
Экран может вести только одна программа, поэтому приложение при работающем сервисе
сообщит, что экран занят.

```sh
sudo systemctl enable --now deepcool-display
```

Опции сервиса (поворот, интервал) задаются через `sudo systemctl edit deepcool-display`:

```ini
[Service]
ExecStart=
ExecStart=/usr/bin/deepcool-display --headless --rotation 90
```

Пакет `.deb` собирается командой `cargo deb` (нужен `cargo install cargo-deb`), готовый файл
появляется в `target/debian/`. При теге `v*` пакет собирает GitHub Actions и прикладывает его к релизу.

## Установка из исходников одной командой

Нужны `cargo`, заголовки libusb и GTK 4 (`libusb-1.0-0-dev libgtk-4-dev` в Debian/Ubuntu,
`libusb gtk4` в Arch):

```sh
sudo ./install.sh                             # приложение
sudo ./install.sh --headless --rotation 90    # сервис без графики с опциями
```

Скрипт собирает бинарник, ставит его в `/usr/local/bin` вместе с udev-правилом, ярлыком,
иконкой и systemd-сервисом. Без `--headless` сервис выключается, и экран ведёт приложение.
С `--headless` сервис сразу запускается и стартует при загрузке, а переданные опции
прописываются в него.

Параметры установщика хранятся в `deepcool-display.service.d/50-deepcool-install.conf`.
При переходе на этот формат с `--headless` скрипт переносит старый трёхстрочный
`override.conf` в `override.conf.bak.*`. Это касается и ручного файла, который точно
повторяет шаблон старого установщика. Остальные файлы и символические ссылки остаются
на месте и могут переопределять параметры скрипта.

Проверка сервиса: `systemctl status deepcool-display`, логи: `journalctl -u deepcool-display -f`.

Удаление: `sudo ./install.sh uninstall`.

## Ручная сборка

```sh
cargo build --release
```

Бинарник: `target/release/deepcool-display`.

## Запуск

```sh
./target/release/deepcool-display                          # приложение
./target/release/deepcool-display --headless -v            # без графики, с показаниями в терминале
./target/release/deepcool-display --help                   # справка
```

Опции:

| Опция | Описание |
|---|---|
| `--headless` | работать без графического интерфейса |
| `--background` | не открывать окно при запуске (так запускает автозапуск) |
| `-i, --interval <сек>` | интервал обновления, по умолчанию 1 с; только с `--headless` |
| `-r, --rotation <град>` | поворот экрана: 0, 90, 180, 270; только с `--headless` |
| `-v, --verbose` | печатать метрики в терминал; только с `--headless` |

Приложение хранит настройки в `~/.config/deepcool-display/settings.json`,
ярлык автозапуска в `~/.config/autostart/io.github.nihilmagnum.DeepcoolDisplay.desktop`.

## Доступ без root (udev)

```sh
sudo cp data/70-deepcool-mystique.rules /etc/udev/rules.d/
sudo udevadm control --reload && sudo udevadm trigger
```

Правило даёт доступ к экрану пользователю, который сидит за компьютером. Пакет и `install.sh`
ставят его сами.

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
