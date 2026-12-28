#!/usr/bin/env bash
# Abre target/debug/rustdian con la bóveda de reference.sh en un display virtual propio.
# Uso: tools/parity/rustdian.sh DIR      Cerrar: kill $(cat DIR/rustdian.pid DIR/rustdian-x.pid)
# Usarlo: RUSTDIAN_CONTROL=DIR/rustdian.sock target/debug/rustdian call state   (herramientas: `call commands`, `mcp`)
# Xvfb no tiene DRI3: hace falta Vulkan por software (paquete vulkan-swrast, o VK_DRIVER_FILES a un lavapipe local).
set -euo pipefail
dir=$(realpath "${1:?falta el directorio de trabajo}"); repo=$(realpath "$(dirname "$0")/../..")
mkdir -p "$dir/config/rustdian"
[ -e "$dir/config/rustdian/config.json" ] || printf '{"last_vault":"%s"}' "$dir/vault" >"$dir/config/rustdian/config.json"
n=140; while [ -e "/tmp/.X11-unix/X$n" ] || [ -e "/tmp/.X$n-lock" ]; do n=$((n + 1)); done
Xvfb ":$n" -screen 0 1360x860x24 >/dev/null 2>&1 & echo $! >"$dir/rustdian-x.pid"; echo ":$n" >"$dir/rustdian.display"
sleep 1
env -u WAYLAND_DISPLAY DISPLAY=":$n" XDG_SESSION_TYPE=x11 XDG_CONFIG_HOME="$dir/config" \
  VK_DRIVER_FILES="${VK_DRIVER_FILES:-/usr/share/vulkan/icd.d/lvp_icd.json}" \
  RUSTDIAN_CONTROL="$dir/rustdian.sock" "$repo/target/debug/rustdian" --control >"$dir/rustdian.log" 2>&1 & echo $! >"$dir/rustdian.pid"
for _ in $(seq 40); do win=$(DISPLAY=":$n" xdotool search --onlyvisible --name rustdian 2>/dev/null | tail -1) && [ -n "$win" ] && break; sleep 0.25; done
[ -n "${win:-}" ] || { echo "Rustdian no abrió; ver $dir/rustdian.log" >&2; exit 1; }
DISPLAY=":$n" xdotool windowmove "$win" 0 0
echo "Captura: DISPLAY=:$n import -window $win salida.png"
