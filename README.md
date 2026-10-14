# AETHERIS ENTERPRISE 🇧🇷

**Engenharia brasileira. Desempenho sem fronteiras.**

Motor independente em Rust para Minecraft Pocket Edition **0.15.10**, aplicação **84**, RakNet **6**. Login assinado, mundo plano, chunks e gameplay criativo básico funcionam com um cliente sintético independente. **Compatibilidade com cliente original e release comercial ainda não foram aprovadas.**

Disponível: tick 20 TPS alvo, ES384, skin, mundo persistente com cache limitado, spawn/movimento validado, chat, seleção de inventário, nove blocos criativos, quebra/colocação, eventos canceláveis, WASM com cotas e métricas. Consulte o [estado de implementação](docs/IMPLEMENTATION_STATUS.md).

## Compilar e executar

Rust 1.99.0, linker C e Python para testes. No ambiente cloud: `source scripts/dev-env.sh` ativa ferramentas retidas.

```bash
cargo build --locked --release
bash scripts/start.sh
```

Console: ola, status, stop. SIGINT/SIGTERM encerram ordenadamente. --no-console desativa stdin; --run-ticks 100 executa passos finitos. Caminhos de plugins/mundo são relativos ao TOML. Cada instância deve ter portas e diretório de mundo próprios.

UDP padrão 19132; HTTP loopback 9090. /ready indica operação pronta para login, **não compatibilidade comprovada**. Status contém ready_for_login e client_compatibility_verified. Métricas/status requerem Bearer se AETHERIS_ADMIN_TOKEN estiver configurado; bind público exige token. Não salvar credenciais no repositório.

Autenticação padrão trusted: raiz pública histórica e assinaturas válidas. SelfSigned é uma opção explícita para identidades autodeclaradas; não autentica conta Mojang nem concede privilégios. O UDP legado implementado não é criptografado. [Modelo de segurança](SECURITY.md).

## Validar

```bash
python3 -m pip install -r scripts/requirements-test.txt
bash scripts/check.sh
```

O cliente sintético usa cryptography somente nos testes; o motor não depende de Python. Verifica assinatura inválida, spawn de 25 chunks, chat/comando WASM, autoridade de movimento, blocos, disconnect e recuperação após novo processo. Testes do cliente original são um marco separado.

## Hospedagem

```bash
docker build -f deploy/docker/Dockerfile -t aetheris-enterprise:local .
python3 scripts/docker_smoke.py
```

O build usa uma base Debian bookworm para não depender da glibc da máquina cloud. Em redes com CA própria, fornecer a autoridade pública via BuildKit secret build_ca; TLS permanece verificado. [Docker, Pterodactyl e systemd](docs/hosting/DEPLOYMENT.md).

- [Arquitetura e limites](docs/architecture/FOUNDATION.md)
- [Pesquisa histórica](docs/protocol/MCPE_0_15_10.md)
- [ABI WASM](docs/plugin-api/ABI_V1.md)
- [Compatibilidade PocketMine](docs/POCKETMINE_COMPATIBILITY.md)
- [Medições do núcleo com mundo](docs/benchmarks/PLAYABLE_FOUNDATION.md)
- [Roteiro](docs/ROADMAP.md)

Não há SLA, certificações, benchmark PocketMine ou licença comercial final publicados.
