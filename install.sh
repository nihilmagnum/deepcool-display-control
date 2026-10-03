#!/usr/bin/env bash
# Установка deepcool-display одной командой:
#   sudo ./install.sh [опции программы]
# Примеры:
#   sudo ./install.sh                  # установка с настройками по умолчанию
#   sudo ./install.sh --rotation 90    # установка с поворотом экрана
#   sudo ./install.sh uninstall        # полное удаление
set -euo pipefail

if [[ $EUID -ne 0 ]]; then
    echo "Запустите от root: sudo ./install.sh" >&2
    exit 1
fi

cd "$(dirname "$0")"

if [[ "${1:-}" == "uninstall" ]]; then
    systemctl disable --now deepcool-display.service 2>/dev/null || true
    rm -f /etc/systemd/system/deepcool-display.service
    rm -rf /etc/systemd/system/deepcool-display.service.d
    rm -f /etc/udev/rules.d/70-deepcool-mystique.rules /etc/udev/rules.d/99-deepcool-mystique.rules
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
install -Dm644 data/70-deepcool-mystique.rules /etc/udev/rules.d/70-deepcool-mystique.rules
sed "s|/usr/bin/deepcool-display|/usr/local/bin/deepcool-display|" data/deepcool-display.service \
    > /etc/systemd/system/deepcool-display.service

# Переданные опции (например --rotation 90) прописываются в сервис
if [[ $# -gt 0 ]]; then
    mkdir -p /etc/systemd/system/deepcool-display.service.d
    cat > /etc/systemd/system/deepcool-display.service.d/override.conf <<EOF
[Service]
ExecStart=
ExecStart=/usr/local/bin/deepcool-display $*
EOF
fi

udevadm control --reload
udevadm trigger

systemctl daemon-reload
systemctl enable --now deepcool-display.service

echo
echo "Готово: сервис запущен и будет стартовать при загрузке."
echo "Проверка:  systemctl status deepcool-display"
echo "Логи:      journalctl -u deepcool-display -f"
