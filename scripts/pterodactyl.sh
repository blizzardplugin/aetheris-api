#!/usr/bin/env bash
set -euo pipefail
cd /home/container
# Arquivos existentes do operador são preservados; defaults só completam instalação nova.
mkdir -p config plugins/hello-world data/world
for file in server.toml aetheris.yml; do
  if [[ ! -e "config/$file" ]]; then cp "/srv/aetheris/config/$file" "config/$file"; fi
done
for plugin in hello-world example-events lua-hello-world admin-bridge; do
  mkdir -p "plugins/$plugin"
  for file in "/srv/aetheris/plugins/$plugin/"*; do
    [[ -f "$file" ]] || continue
    destination="plugins/$plugin/$(basename "$file")"
    if [[ ! -e "$destination" ]]; then cp "$file" "$destination"; fi
  done
done
if [[ ! ${SERVER_PORT:-} =~ ^[0-9]+$ ]] || ((SERVER_PORT < 1 || SERVER_PORT > 65535)); then
  echo 'SERVER_PORT deve ser uma porta UDP válida.' >&2
  exit 1
fi
export AETHERIS_UDP_BIND="0.0.0.0:$SERVER_PORT"
exec /usr/local/bin/aetheris-server --config config/server.toml
