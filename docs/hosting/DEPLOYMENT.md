# Hospedagem Linux

## Docker

Build: `docker build -f deploy/docker/Dockerfile -t aetheris-enterprise:local .`. Compila Rust 1.99.0 em Debian bookworm com Cargo.lock; inclui aetheris-server e aetheris-cli; executa como UID/GID 1000, suporta SIGTERM e healthcheck. Dados em /srv/aetheris/data. O binário nativo da máquina cloud pode exigir glibc mais nova; preferir artifact do build bookworm para outros hosts.

Em proxy com CA própria foi usado `docker build --secret id=build_ca,src="$CODEX_PROXY_CERT" -f deploy/docker/Dockerfile -t aetheris-enterprise:local .`. A CA é pública e já confiável do ambiente, não credencial. É instalada apenas no estágio de build; TLS/checksums continuam verificados. Em rede com CA padrão, omitir secret.

```bash
docker volume create aetheris-world
docker run --name aetheris-dev --memory 512m --cpus 2 \
  -p 19132:19132/udp -v aetheris-world:/srv/aetheris/data \
  aetheris-enterprise:local
docker stop --time 20 aetheris-dev
```

/ready=200 significa auth/mundo inicial/tick operacionais, não compatibilidade comprovada com MCPE original. HTTP padrão é loopback do contêiner. Exposição administrativa requer bind, token real e TLS/rede privada. Não gravar token em argumentos/arquivos do projeto. Em tradução NAT, AETHERIS_UDP_BIND deve coincidir com a porta externa do handshake histórico.

`python3 scripts/docker_smoke.py` testa imagem/UDP/login/spawn, HTTP/auth, CLI license init/world inspect e shutdown com recursos limitados. Cria/remove somente contêineres próprios. Resultado em docker-validation.json.

## Pterodactyl prioritário

Egg PTDL_v2: deploy/pterodactyl/egg-aetheris.json. Construir/publicar imagem no registry do operador ou carregá-la no Docker do host Wings. Não existe registry público do produto. Installer/runtime usam a mesma imagem.

Installer completa somente arquivos ausentes em /mnt/server. Launcher /srv/aetheris/pterodactyl.sh preserva TOML/plugins e aplica SERVER_PORT sem reescrever arquivos; diretório de mundo segue configuração. Porta principal UDP; stop via console; ready_for_login=true identifica operação pronta. Fazer backup do volume antes de atualizar.

Launcher foi testado no Docker, incluindo preservação byte a byte do TOML. Importação/execução no painel Wings real: NOT VERIFIED. author example.invalid é metadata obrigatória de exemplo, não contato real. Credenciais de registry pertencem aos mecanismos do painel.

## systemd

Unit: deploy/systemd/aetheris.service. Instalar binário/config/plugins em /opt/aetheris, criar usuário/grupo aetheris e data com dono apropriado. Configuração usa filesystem readonly exceto data, NoNewPrivileges, PrivateTmp, limites e restart on-failure. Wasmtime JIT requer memória executável; MemoryDenyWriteExecute não é usado. Proteger /etc/aetheris/environment para credenciais opcionais. Host systemd real: NOT VERIFIED.

## Limites

Multicraft/AMP, licenciamento comercial, release e densidade de instâncias continuam pendentes. Quatro clientes locais não comprovam escala comercial. BuildKit/caches são reproduzíveis; não apagar dados do mundo para resolver falta de espaço de build.
