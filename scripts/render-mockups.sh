#!/usr/bin/env bash
# Пересобрать макеты: design/mockups/gen.py -> HTML -> PNG (нужен wkhtmltoimage и шрифт Monocraft в ~/.fonts)
set -e
cd "$(dirname "$0")/../design/mockups"
mkdir -p ~/.fonts && cp ../../crates/lite/assets/Monocraft.ttf ~/.fonts/ && fc-cache -f >/dev/null 2>&1 || true
python3 gen.py
for n in home editor catalog; do wkhtmltoimage --quiet --width 1280 --height 760 $n.html $n.png; done
