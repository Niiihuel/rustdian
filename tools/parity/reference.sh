#!/usr/bin/env bash
# Abre el Obsidian instalado como referencia: perfil y bóveda aislados, display virtual, CDP en :9333 (o PARITY_PORT).
# Uso: tools/parity/reference.sh DIR     Cerrar: kill $(cat DIR/obsidian.pid DIR/obsidian-x.pid)
set -euo pipefail
port=${PARITY_PORT:-9333}; dir=$(realpath -m "${1:?falta el directorio de trabajo}"); mkdir -p "$dir/profile" "$dir/vault/Carpeta"
cd "$dir/vault"
printf -- '---\ntitle: Inicio\ntags: [demo, grafo]\nfecha: 2026-01-15\nhecho: true\nnumero: 42\n---\n# Inicio\n\nEnlace a [[Beta]] y a [[Gamma|alias de Gamma]] y a [[No existe]].\n\n- [ ] tarea\n- [x] hecha\n\n> cita\n\n`codigo` **negrita** *italica* #etiqueta\n' >Inicio.md
printf '# Beta\n\nVuelve a [[Inicio]] y va a [[Gamma]].\n' >Beta.md
printf '# Gamma\n\nMenciona Inicio sin enlace. [[Carpeta/Delta]]\n' >Gamma.md
printf '# Delta\n\n[[Beta]]\n' >Carpeta/Delta.md
printf 'Nota suelta\n' >Huerfana.md
# updateDisabled: sin esto Obsidian se actualiza solo y cambia la referencia.
printf '{"updateDisabled":true,"vaults":{"aaaaaaaaaaaaaaaa":{"path":"%s","ts":1700000000000,"open":true}}}' "$dir/vault" >"$dir/profile/obsidian.json"
printf '{"x":0,"y":0,"width":1360,"height":860}' >"$dir/profile/aaaaaaaaaaaaaaaa.json"
n=140; while [ -e "/tmp/.X11-unix/X$n" ] || [ -e "/tmp/.X$n-lock" ]; do n=$((n + 1)); done
Xvfb ":$n" -screen 0 1360x860x24 >/dev/null 2>&1 & echo $! >"$dir/obsidian-x.pid"; echo ":$n" >"$dir/obsidian.display"
sleep 1
env -u WAYLAND_DISPLAY DISPLAY=":$n" XDG_SESSION_TYPE=x11 electron43 /usr/lib/obsidian/app.asar \
  --user-data-dir="$dir/profile" --ozone-platform=x11 --remote-debugging-port="$port" \
  --remote-debugging-address=127.0.0.1 --use-gl=angle --use-angle=swiftshader --enable-unsafe-swiftshader \
  >"$dir/obsidian.log" 2>&1 & echo $! >"$dir/obsidian.pid"
# Electron abre la ventana 1 px más chica en cada eje: se la lleva al tamaño exacto.
for _ in $(seq 40); do curl -s --max-time 1 "http://127.0.0.1:$port/json/list" | grep -q app://obsidian.md/index.html && { sleep 1; DISPLAY=":$n" xdotool search --onlyvisible --name Obsidian windowsize 1360 860; exit 0; }; sleep 0.5; done
echo "Obsidian no respondió; ver $dir/obsidian.log" >&2; exit 1
