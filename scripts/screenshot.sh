#!/usr/bin/env bash
# Скриншот окна egui/Tauri в Xvfb. Использование: scripts/screenshot.sh <бинарь> <файл.png> [секунд ожидания] [аргументы...]
# Нужны: xvfb, xdotool, imagemagick (import), mesa (программный OpenGL).
set -e
BIN="$1"; OUT="$2"; WAIT="${3:-8}"; shift 3 || true
LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a -s "-screen 0 1020x700x24" bash -c "\"$BIN\" $* & sleep $WAIT; xdotool search --name KBOKlaunch windowfocus 2>/dev/null || true; sleep 0.5; import -window root \"$OUT\"; kill %1"
