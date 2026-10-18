# Releases e distribuição privada

Os pacotes contêm servidor, CLI, worker, configurações iniciais separadas em `defaults/`, integrações, licença e inventário/avisos das dependências. Não incluem mundos, credenciais ou configurações de clientes. O fluxo de distribuição não emite nem valida pagamento de licenças.

Linux x86_64 usa Debian bookworm/glibc 2.36. Windows 10/Server 2019+ x86_64 usa MSVC e requer o runtime Visual C++ x64; Lua usa seccomp em Linux ou AppContainer/Job Object em Windows x86_64; compilação cruzada não substitui a validação nativa Windows. Outras arquiteturas não são anunciadas.

Antes de extrair, confira o SHA-256 do arquivo com um valor recebido por um canal confiável. Checksums e o manifesto detectam alteração; não autenticam o distribuidor sozinhos. Extraia num diretório novo. Python 3.11+ é necessário para instalação/atualização; o servidor é um executável nativo.

```bash
sha256sum -c aetheris-VERSAO-x86_64-unknown-linux-gnu.zip.sha256
unzip aetheris-VERSAO-x86_64-unknown-linux-gnu.zip -d pacote
python3 pacote/release_installer.py verify --package pacote
python3 pacote/release_installer.py install --package pacote --destination ./instancia
cd instancia
./versions/VERSAO/aetheris-server --config config/server.toml
```

O pai de `--destination` deve existir. O instalador publica cada versão por renomeação de diretório; uma versão existente com conteúdo diferente é recusada. Configurações e plugins existentes, inclusive arquivos vazios, são preservados. Configurações novas só completam arquivos ausentes. `data/` é criado vazio em instalação nova e nunca copiado do build. Links nos caminhos gerenciados são recusados. Se a instalação for interrompida, execute-a novamente; diretórios `.install-*` abandonados podem ser inspecionados/removidos com a instância parada.

Para atualizar: pare pelo console (`stop`), aguarde término e faça backup integral; instale o novo pacote; selecione a nova versão no painel. O instalador não muda a versão em execução nem apaga versões antigas. Rollback do executável pode exigir restaurar o backup compatível dos dados: novos formatos de mundos não viram formatos antigos pela troca de binário.

## Build e arquivos offline

`source scripts/dev-env.sh` ativa a toolchain do ambiente cloud. Se o home do cloud for somente leitura, use `export BUILDX_CONFIG=/workspace/.cache/aetheris-buildx` e `mkdir -p "$BUILDX_CONFIG"` antes do build; isso mantém o cache gravável sem alterar HOME. `scripts/build_release.py` constrói uma imagem Linux, extrai seus binários portáveis, gera ZIP/tar.gz, checksums e um arquivo da imagem para `docker load`. Nenhum registry é alterado. `--image` escolhe uma tag local. O diretório de saída deve estar vazio para aquela versão.

```bash
python3 scripts/build_release.py --version 0.1.0-local.f354169 --out dist
# Para rede com a CA pública do proxy de build já confiável:
# python3 scripts/build_release.py ... --build-ca CAMINHO_CA
sha256sum -c dist/SHA256SUMS
# Importação offline no destino:
docker load --input dist/aetheris-0.1.0-local.f354169-linux-amd64-image.tar
```

A versão base deve corresponder a `Cargo.toml`; versões locais usam prerelease. O manifesto registra revisão, árvore suja, plataforma, modos, tamanho e hash por arquivo. Empacotamento tem datas normalizadas por `SOURCE_DATE_EPOCH` (padrão: data do commit); isto não promete compilação Rust bit a bit reproduzível. `package_release.py` aceita binários previamente compilados, verifica arquitetura e recusa ELF que exige glibc posterior a 2.36.

A automação `.github/workflows/release.yml` prepara Linux/Windows e artefatos de CI. Publicação é uma ação manual separada, desativada por padrão, usando o environment `release`. O job não altera a visibilidade de um registry existente; configure o destino privado antes de acioná-lo. Distribua somente aos adquirentes autorizados, por repositório/registry privados ou transferência offline. Não exponha credenciais em templates ou argumentos. GitHub/GHCR não substituem o controle comercial de quem recebe os arquivos.

## Painéis

Veja [Multicraft e AMP](PANELS.md). A imagem standalone conserva o contrato Docker/Pterodactyl; não é uma imagem `ampbase`. Executar os adaptadores contra um servidor real demonstra seus comandos e persistência; importar e operar um painel comercial continua exigindo homologação na instalação do operador.
