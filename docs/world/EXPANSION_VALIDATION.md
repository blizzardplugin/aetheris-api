# Bordas, expansão e mundos grandes

Entrega local sobre `8c8ed6a` (última publicação consultada). **Sem commit, push ou PR desta entrega.** O marco avalia os sete geradores existentes: flat, terrain, biomes, underground, nature, landscape e climate. Não substitui sua identidade `*-v1` nem muda seu terreno para uma mesma seed.

## Critérios e alcance

| Frente | Verificação |
| --- | --- |
| Coordenadas | Roundtrip global/chunk/local, negativos em -1/-16/-17 e transições de região de 32 chunks; limites inteiros sem overflow |
| Envelope | Colunas 16×16×128, metadata, altura real do último bloco, biomas e bedrock preservados |
| Determinismo | Sete geradores, seeds zero/MIN/MAX de i32, ordens direta/reversa e pontos próximos de ±1.000.000 blocos |
| Fronteiras de população | Copa cruzando quatro chunks, ravina aberta, bacia de lago e entrada/piso de ruína, incluindo negativos e esquinas |
| Expansão | Releitura de todos os chunks já escritos após crescimento, mutações espaçadas e reabertura do diretório |
| Identidade | Seed/gerador incompatíveis recusados, metadados preservados e consulta ausente sem geração implícita |
| Falhas | CRC inválido é erro, não ausência/regeneração; regiões com erro têm retenção limitada; chunk não endereçável não expulsa dados válidos |
| UDP | Cenário de expansão/reinício em múltiplas áreas, blocos preservados e cache pequeno; resultado final registrado no relatório desta entrega |

As verificações automatizadas aprovam esses contratos e cargas, não todos os mundos matematicamente possíveis nem o comportamento visual do cliente proprietário. Nenhum mundo real do operador foi fornecido nesta execução.

## Correções

`ChunkPos::block_origin()` verifica a origem e a última célula do chunk no domínio de blocos i32. `World::insert` e o carregador do jogo rejeitam posições impossíveis antes de desalojar um chunk, iniciar iluminação ou gerar/ler a fonte. A regressão foi reproduzida antes da correção: a inserção inválida retornava sucesso e expulsava o chunk válido. Os geradores matemáticos puros continuam capazes de produzir coordenadas mais amplas para testes; isso não amplia o limite jogável do protocolo/motor.

A retenção de erros do jogo agora tem teto de **capacidade do cache + 256** entradas. Entradas residentes permanecem bloqueadas, preservando a proteção de dados cuja gravação falhou; a memória do conjunto de falhas não cresce indefinidamente com regiões exploradas. Erros continuam nos logs/métricas e causam o tratamento explícito já existente. Regiões não residentes antigas podem ser tentadas novamente numa nova solicitação.

A inicialização também verifica se cabem uma visão completa e o spawn fixado no cache, antes de criar diretório, abrir fonte ou iniciar workers. Mínimos atuais, incluindo o índice de portais: visão 1 → 2 MiB; 2 → 6 MiB; 3 → 10 MiB; 4 → 16 MiB. São mínimos para uma visão e spawn, não garantia de capacidade para jogadores em regiões distintas. O teste reproduziu a aceitação indevida de cache de 1 MiB para visão 2 antes da correção.

O teste de identidades de gerador também inclui Landscape, antes ausente daquela matriz. Nenhuma configuração, seed, diretório de mundo ou dado do operador foi trocado.

## Mundos grandes e medições

O probe `world_growth_probe` usa um mundo temporário independente por processo, cache de oito entradas e diretórios reais de persistência. Gera, salva, modifica a cada 97 chunks, força expulsão e releitura reversa, fecha/reabre, valida CRC/dados e recusa mudanças de seed/gerador. Corrompe somente um arquivo temporário para conferir que ele não é regenerado silenciosamente.

Foram executados **1.024 chunks por gerador**, mais **8.192 chunks flat** com seed i32 mínima: 15.360 chunks nos perfis primários, além das releituras/amostras. Os oito perfis mantiveram no máximo oito chunks residentes. Há uma região densa e quatro amostras esparsas nos quadrantes próximos do limite jogável; isso não significa preencher um quadrado de dois milhões de blocos de lado.

Resultados medidos e condições completas no [JSON dos perfis](../validation/world-expansion-benchmark.json). Sem aquecimento; um processo por perfil, execução serial. CPU observada: AMD EPYC 9V74 80-Core Processor; cgroup de quatro CPUs e 32 GiB, Linux/glibc e demais detalhes no JSON.

| Gerador | Chunks | Máximo residente | Geração p50 ms | p95 ms | p99 ms | Pico RSS do probe MiB |
| --- | --- | --- | --- | --- | --- | --- |
| flat-v1 | 1024 | 8 | 0.088 | 0.295 | 0.562 | 3.38 |
| terrain-v1 | 1024 | 8 | 0.147 | 0.394 | 0.712 | 3.38 |
| biomes-v1 | 1024 | 8 | 0.160 | 0.373 | 1.106 | 3.37 |
| underground-v1 | 1024 | 8 | 0.780 | 1.266 | 2.424 | 3.38 |
| nature-v1 | 1024 | 8 | 0.943 | 1.547 | 2.620 | 3.37 |
| landscape-v1 | 1024 | 8 | 0.988 | 1.665 | 3.439 | 3.27 |
| climate-v1 | 1024 | 8 | 0.959 | 1.591 | 2.608 | 3.37 |
| flat-v1 | 8192 | 8 | 0.084 | 0.238 | 0.417 | 4.75 |

A medição usa Linux x86_64 e `/tmp` **tmpfs**, com fsync real: não mede throughput/latência de SSD nem falha física de energia. RSS é apenas o processo do probe; arquivos tmpfs e cache do SO consomem memória fora desse RSS. O probe não inclui Tokio/RakNet/Wasmtime, jogadores ou entidades. Seus valores não são a memória do servidor completo, TPS sob carga ou densidade comercial.

```bash
source scripts/dev-env.sh # ambiente cloud; fora dele, usar Rust estável instalado
cargo build --locked --release -p aetheris-storage --example world_growth_probe
# Sete geradores e o perfil maior; não inicia servidor nem toca mundos existentes:
python3 scripts/world_growth_smoke.py --offline-only --chunks 1024 --large-chunks 8192
# Inclui rede/reinícios do servidor release; perfil rápido integrado ao check.sh:
cargo build --locked --release
python3 scripts/world_growth_smoke.py
```

Opções do probe: `--generator`, `--seed`, `--chunks` (16..16384), `--cache-entries` (4..128, menor que chunks). Sempre usa diretório temporário; não aceita um mundo ativo como destino. Não há alocação de todos os payloads em RAM: manifestos e amostras têm tamanho limitado pela cota de chunks. Ao aumentar a carga, reservar espaço/memória do filesystem temporário além do cache do processo.

## PocketMine como referência e geração vanilla

Foi consultado o repositório fornecido, revisão [65274c8](https://github.com/yToqst/PMMP-API-2.0.0-MCPE-0.15.10-/tree/65274c89ccbe3708e364b063b8c178c6a2ae452d). A distribuição contém `PocketMine-MP.phar`; seus arquivos foram lidos como dados, validando manifesto, CRC e assinatura de integridade. PHP não foi executado nem incorporado. Os cabeçalhos consultados declaram LGPL v3 ou posterior; `Normal.php` identifica uma variante ImagicalMine.

Referências internas ao PHAR: `level/Level.php` (coordenadas/hashes/altura), `level/generator/Generator.php`, `level/generator/normal/Normal.php` e `utils/Random.php`. O layout local usa x/z de 16 e y de 128. O Normal da referência usa Simplex e seleção/suavização de biomas, declara nível de água 62 e profundidade de bedrock 5, e reinicializa o PRNG por chunk. Esses fatos ajudam a definir testes de domínio/população; não tornam seu resultado idêntico ao gerador fechado do aplicativo original. Hashes dos arquivos e revisão consultada constam no relatório.

**Igualdade vanilla por seed não foi implementada nem certificada.** Os v1 usam ruído inteiro, distribuição/biomas e estruturas próprios; ravinas próprias são uma extensão deliberada. A referência possui oceano/rio/pântano e outros caminhos que não correspondem aos presets atuais. Reproduzir o Normal do PocketMine também seria um contrato distinto de reproduzir exatamente o cliente vanilla. Esta entrega conclui critérios de validação dos geradores existentes dentro das cargas registradas, não declara todos os recursos de geração vanilla presentes.

Para uma futura geração com outro conjunto de recursos, criar identidade/preset versionado próprio e validar população/biomas/estruturas separadamente. Não reescrever `*-v1` para expandir um mundo antigo com algoritmo diferente. Comparação voxel a voxel requer um conjunto independente de mundos do cliente original, com seed, versão, área e hashes conhecidos.

## Validação da entrega

**VERIFIED nas cargas registradas:** suíte integral, exit 0, com 696 testes Rust, 16 parsers SDK, 42 testes Python, fmt/Clippy estrito, release e guests WASM. Cenário UDP passou em seis fases, incluindo quadrantes próximos de ±1.000.000 e retorno à primeira área; terreno e bloco colocado foram preservados. [Relatório/fontes/referência](../validation/world-expansion.json), [UDP](../validation/world-expansion-udp.json), [log integral](../validation/world-expansion-check.txt) e [estado de implementação](../IMPLEMENTATION_STATUS.md). iPhone original, Windows/Docker desta revisão, mundo real do operador e capacidade comercial continuam com aceitação própria. Esta seção não atribui os testes antigos da referência ao código Rust.
