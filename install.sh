#!/usr/bin/env bash
# Установка deepcool-display из исходников:
#   sudo ./install.sh                             # приложение со значком в панели
#   sudo ./install.sh --headless [опции]          # сервис без графики, например --rotation 90
#   sudo ./install.sh uninstall                   # полное удаление
set -euo pipefail

if [[ $EUID -ne 0 ]]; then
    echo "Запустите от root: sudo ./install.sh" >&2
    exit 1
fi

cd "$(dirname "$0")"

app_id=io.github.nihilmagnum.DeepcoolDisplay
rules=/etc/udev/rules.d/70-deepcool-mystique.rules
unit=/etc/systemd/system/deepcool-display.service
options="$unit.d/50-deepcool-install.conf"
override="$unit.d/override.conf"

is_legacy_override() {
    [[ -f "$override" && ! -L "$override" && ! -e "$options" ]] || return 1
    local -a lines
    mapfile -t lines < "$override"
    [[ ${#lines[@]} -eq 3 &&
        ${lines[0]} == '[Service]' &&
        ${lines[1]} == 'ExecStart=' &&
        ${lines[2]} =~ ^ExecStart=/usr/local/bin/deepcool-display\ --headless(\ .*)?$ ]]
}

if [[ "${1:-}" == "uninstall" ]]; then
    systemctl disable --now deepcool-display.service 2>/dev/null || true
    rm -f "$unit"
    rm -f "$options"
    rm -f "$rules" /etc/udev/rules.d/99-deepcool-mystique.rules
    rm -f "/usr/local/share/applications/$app_id.desktop"
    rm -f "/usr/local/share/icons/hicolor/scalable/apps/$app_id.svg"
    rm -f /usr/local/bin/deepcool-display
    systemctl daemon-reload
    udevadm control --reload
    echo "Удалено."
    exit 0
fi

# Сборка от обычного пользователя, чтобы target/ не стал root-owned
if [[ -n "${SUDO_USER:-}" ]]; then
    sudo -u "$SUDO_USER" cargo build --release
else
    cargo build --release
fi

install -Dm755 target/release/deepcool-display /usr/local/bin/deepcool-display
rm -f /etc/udev/rules.d/99-deepcool-mystique.rules
install -Dm644 data/70-deepcool-mystique.rules "$rules"
install -Dm644 "data/$app_id.desktop" "/usr/local/share/applications/$app_id.desktop"
install -Dm644 "data/$app_id.svg" "/usr/local/share/icons/hicolor/scalable/apps/$app_id.svg"
gtk4-update-icon-cache -q -t /usr/local/share/icons/hicolor 2>/dev/null || true
sed "s|/usr/bin/deepcool-display|/usr/local/bin/deepcool-display|" data/deepcool-display.service > "$unit"

udevadm control --reload
udevadm trigger --subsystem-match=usb --attr-match=idVendor=3633
systemctl daemon-reload

if [[ "${1:-}" != "--headless" ]]; then
    # Экран может вести только одна программа, поэтому сервис уступает его приложению.
    systemctl disable --now deepcool-display.service 2>/dev/null || true
    rm -f "$options"
    systemctl daemon-reload
    echo
    echo "Готово: запустите DeepCool Display из списка приложений."
    exit 0
fi

mkdir -p "$unit.d"
if is_legacy_override; then
    backup=$(mktemp "$override.bak.XXXXXX")
    mv -- "$override" "$backup"
    echo "Прежние параметры запуска перенесены в $backup." >&2
elif [[ -f "$override" ]]; then
    echo "Сохранён $override. Его настройки могут переопределить параметры установки." >&2
fi
cat > "$options" <<CONF
[Service]
ExecStart=
ExecStart=/usr/local/bin/deepcool-display $*
CONF
systemctl daemon-reload
systemctl enable --now deepcool-display.service
systemctl restart deepcool-display.service

echo
echo "Готово: сервис запущен и будет стартовать при загрузке."
echo "Проверка:  systemctl status deepcool-display"
echo "Логи:      journalctl -u deepcool-display -f"
