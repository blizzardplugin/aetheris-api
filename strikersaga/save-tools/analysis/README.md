# Reprodução da análise estática

Estas ferramentas apoiaram a recuperação do formato de save. Não são um
cliente injetável. O leitor desserializa metadados do snapshot sem chamar
funções Dart do aplicativo. O desassemblador anota referências a constantes e
nomes recuperados; não executa o código ARM64.

Alvo único: Striker Saga 1.2.55/build 1026, `App.framework/App`, 38.709.152 bytes,
SHA-256 `e0b43de7bbfd0ba505ec43a8cd2a13802d477d2cabe368e6975f18af889d3638`.
O [direcionamento](../CONTINUAR-NO-CODEX.md) informa a release privada da IPA.
Confira esse hash antes de usar o leitor: offsets e o campo FormatException
estão vinculados a esse binário e a esse SDK. Não reutilize em outras versões.

## Fontes e dependências

Procedimento usado em Linux x86-64 com GCC 14.2, CMake, Ninja, Python 3 e ICU
76.1. Instale os pacotes de desenvolvimento do ICU, o compilador e as demais
ferramentas conforme a distribuição. Capstone é necessário para o Python:

```sh
python3 -m venv analysis-env
. analysis-env/bin/activate
python3 -m pip install cmake ninja capstone
git clone https://github.com/worawit/blutter.git blutter
git -C blutter checkout 4a60ac648bf448c5a7596437243bcd0b9376fdf0
git clone --filter=blob:none --sparse --branch 3.13.2 https://github.com/dart-lang/sdk.git dart-sdk
git -C dart-sdk sparse-checkout set runtime tools third_party/double-conversion
git -C dart-sdk rev-parse HEAD
```

O HEAD do SDK deve ser `60a57cd42d64dc03e9f07aa60a2e250755c1ef28`.
As ferramentas auxiliares e o template CMake são do Blutter no commit acima;
seu repositório contém a licença correspondente. Não é necessário rodar o
analisador completo do Blutter.

## Compilar somente a biblioteca de metadados

Execute da pasta que contém `blutter/` e `dart-sdk/`:

```sh
python3 blutter/scripts/dartvm_make_version.py dart-sdk 0451907c2eaa8467e848c0067bfe8ed4
python3 blutter/scripts/dartvm_create_srclist.py dart-sdk
python3 - <<'PY'
from pathlib import Path
template = Path('blutter/scripts/CMakeLists.txt').read_text()
template = template.replace('VERSION_PLACE_HOLDER', '3.13.2')
template = template.replace('CXX_STD_PLACE_HOLDER', '20')
template = template.replace('-O3 -fno-ident', '-O0 -fno-ident')
template = template.replace('set(target_os "DART_TARGET_OS_MACOS_IOS")',
    'set(target_os "DART_TARGET_OS_MACOS;DART_TARGET_OS_MACOS_IOS")')
Path('dart-sdk/CMakeLists.txt').write_text(template)
Path('dart-sdk/Config.cmake.in').write_text(
    '@PACKAGE_INIT@\ninclude("${CMAKE_CURRENT_LIST_DIR}/dartvmTarget.cmake")\n')
PY
cmake -S dart-sdk -B dart-build -G Ninja \
  -DTARGET_OS=ios -DTARGET_ARCH=arm64 -DCOMPRESSED_PTRS=0 \
  -DCMAKE_BUILD_TYPE=Release
cmake --build dart-build --target dartvm3.13.2_ios_arm64 --parallel 4
```

Caso ICU esteja extraído sem instalação, passe ao CMake
`-DICU_INCLUDE_DIR=/caminho/include` e
`-DICU_UC_LIBRARY_RELEASE=/caminho/libicuuc.so.76`.
Esse foi o método usado neste ambiente com o pacote oficial Debian
`libicu-dev_76.1-4_amd64.deb`. Não adicione o executável ao template CMake: o
export de includes relativos do template interfere nessa configuração.

## Compilar e executar o leitor

Defina `ANALYSIS_DIR` como o caminho absoluto desta pasta e `APP_BIN` como o
caminho do Mach-O extraído. Os comandos abaixo assumem ICU instalado no sistema;
com ICU extraído, acrescente seu diretório de headers ao compilador e informe
a biblioteca correspondente no lugar de `-licuuc`.

```sh
g++ -std=c++20 -O0 -fno-rtti \
  -DDART_PRECOMPILED_RUNTIME -DDART_TARGET_OS_MACOS -DDART_TARGET_OS_MACOS_IOS \
  -DDART_TARGET_OS_WINDOWS_UWP -DEXCLUDE_CFE_AND_KERNEL_PLATFORM -DNDEBUG -DPRODUCT \
  -DTARGET_ARCH_ARM64 -DU_USING_ICU_NAMESPACE=0 -D_HAS_EXCEPTIONS=0 \
  -Idart-sdk/runtime "$ANALYSIS_DIR/snapshot_inspect.cpp" \
  dart-build/libdartvm3.13.2_ios_arm64.a -licuuc -ldl -lpthread -o snapshot_inspect
printf '%s  %s\n' \
  e0b43de7bbfd0ba505ec43a8cd2a13802d477d2cabe368e6975f18af889d3638 \
  "$APP_BIN" | sha256sum --check
mkdir -p metadata
ulimit -c 0
timeout 60s ./snapshot_inspect "$APP_BIN" metadata
python3 "$ANALYSIS_DIR/disassemble.py" --app "$APP_BIN" --metadata-dir metadata \
  LocalDataSource.getWorldLeagues SimulatedLeague.fromMap > selected-functions.asm
```

Execute os comandos em um shell que interrompa em caso de erro, por exemplo
`set -euo pipefail`. O leitor cria `pool.jsonl` e `functions.jsonl` no diretório
existente. Na execução conferida retornou 107.788 entradas de pool e 57.633
objetos Code; nem todo objeto Code tem proprietário Function.

## Limites da evidência

- Maps/Sets/Arrays têm profundidade e tamanho limitados, até 100 elementos.
  Listas imutáveis e outros objetos podem aparecer apenas como descrição.
- O acesso a `FormatException.message` usa o layout observado neste SDK.
- O rastreamento de registradores no desassemblador é linear. Desvios podem
  invalidar uma anotação; confirme o fluxo antes de concluir algo.
- A chave de pool tem tag de objeto; referências PP usam deslocamento menos um.
- O procedimento não testa o carregamento de uma carreira, o validador Dart do
  save ou o comportamento no iPhone. Onze testes Python cobrem o conversor.
- Mantenha os JSONL completos locais: podem conter constantes alheias ao save.
  Esta pasta ignora esses arquivos e os binários gerados.

O leitor e o desassemblador foram executados contra o binário identificado.
O procedimento de compilação acima documenta o build realizado; dependências
de uma nova máquina podem exigir ajustes de paths do ICU e de ferramentas.
