#!/usr/bin/env bash
set -euo pipefail
cd /home/container
# Arquivos existentes do operador são preservados; defaults só completam instalação nova.
mkdir -p config plugins/hello-world data/world
if [[ ! -e config/server.toml ]]; then cp /srv/aetheris/config/server.toml config/server.toml; fi
for item in plugin.toml plugin.wat; do
  if [[ ! -e "plugins/hello-world/$item" ]]; then cp "/srv/aetheris/plugins/hello-world/$item" "plugins/hello-world/$item"; fi
done
if [[ ! ${SERVER_PORT:-} =~ ^[0-9]+$ ]] || ((SERVER_PORT < 1 || SERVER_PORT > 65535)); then
  echo 'SERVER_PORT deve ser uma porta UDP válida.' >&2
  exit 1
fi
export AETHERIS_UDP_BIND="0.0.0.0:$SERVER_PORT"
exec /usr/local/bin/aetheris-server --config config/server.toml
