# Geração Nether e comparação por seed

**Estado: PARTIAL. A reprodução dos mundos vanilla MCPE 0.15.10 pela mesma
seed NÃO ESTÁ IMPLEMENTADA.** `nether-v1` é uma implementação Aetheris de
terreno clássico e fortalezas. Não se deve anunciá-la como o algoritmo original,
nem interpretar fixtures geradas pelo próprio projeto como prova de paridade.
Os geradores Overworld publicados continuam próprios e inalterados.

## Uso

Para um mundo novo, use `config/nether.toml` ou configure:

```toml
[world]
path = "../data/world-nether"
seed = 12345
generator = "nether"
dimension = "nether"
spawn_on_surface = true
spawn = [0.5, 4.0, 0.5]
```

O spawn automático procura piso com dois blocos de ar dentro de uma cavidade;
não coloca o jogador acima do teto. A coluna precisa conter um piso seguro;
caso contrário, o startup recusa o spawn e pede outra coordenada. A colisão
completa do corpo continua validada pelo caminho comum da engine. Nenhum
terreno é destruído para tornar um spawn inválido aceitável.

O mundo pode ser conectado pelo catálogo e `portal_target` descritos em
[DIMENSIONS_AND_PORTALS](../gameplay/DIMENSIONS_AND_PORTALS.md). O gerador
exige `dimension = "nether"`; fontes históricas não podem ser combinadas com
ele. `world.toml` vincula a identidade `nether-v1` e a seed; trocar o algoritmo
ou a seed de um mundo existente é recusado. O padrão da distribuição continua
preservando mundos existentes. Não altere manualmente os metadados para forçar
a troca: escolha outro diretório ou mantenha o mundo migrado.

## Implementação

- Altura histórica de 128 blocos, bioma Hell 8, céu apagado, teto e piso de
  bedrock irregulares; cavernas volumétricas, netherrack e lava abaixo de Y32.
- Improved Perlin, LCG de 48 bits e mistura de oitavas com malha 4×8×4.
  A formulação clássica foi consultada no Glowstone sob MIT; avisos constam em
  `third_party/glowstone` e acompanham pacotes/imagens oficiais. O PRNG e a
  população deste gerador não são os do MCPE original.
- Soul sand, gravel, quartzo, glowstone pendente, fogo e cogumelos; âncoras
  globais com halo e escrita restrita ao chunk solicitado.
- Fortalezas com pontes, cruzamentos grandes/pequenos, escadas abertas/fechadas,
  plataformas de blaze, entradas com poço de lava, corredores, cruzamentos
  internos, curvas, balcões, jardins de nether wart e terminações. Planejamento
  por região, rotação, conectividade e caixas de colisão; pilares até a base.
- Baús usam os contêineres públicos existentes e uma tabela de itens históricos.
  Terreno e loot inicial são persistidos juntos no redo journal. Nunca se repõe
  loot ao carregar um chunk existente; tombstones/alterações do operador vencem
  a receita de geração. Chunk ausente com contêineres sobreviventes é recusado.
- Spawners de blaze usam `LegacySpawner`, incluindo ativação por proximidade,
  limites de população e delay persistente. Registro idempotente não reinicia o
  relógio; bloco destruído não é recriado. Permanecem as cotas existentes de
  1024 spawners persistentes por mundo. Ao atingir a cota, novos chunks com
  spawners não são ativados; erro explícito preserva o estado e desconecta os
  clientes afetados. Não há descarte silencioso nem expansão ilimitada do snapshot.
- Geração, compressão e primeira gravação ficam no worker existente. O mesmo
  caminho transacional atende geração na busca de portais; não existe plugin
  obrigatório ou segundo sistema de armazenamento.

As formas, o sorteio/posicionamento das peças, os veios e o loot não são
reproduções certificadas do jogo original. Há até 128 peças por fortaleza,
profundidade 20 e alcance de 128 blocos a partir da peça inicial. Esses limites
fazem parte da identidade do gerador. Não foram implementados nesta etapa
carvers idênticos ao vanilla, sua sequência de população, regras específicas de
spawn em toda a área da fortaleza ou a reprodução do Overworld original.

## Exportação e comparação offline

```sh
aetheris-cli world generate --generator nether --seed 12345 \
  --chunk-x 0 --chunk-z 0 --output-columns /tmp/nether-0-0.columns

aetheris-cli world generate --generator nether --seed 12345 \
  --chunk-x 0 --chunk-z 0 --reference-columns /copia/nether-0-0.columns
```

O JSON inclui contagens de blocos, baús/spawners locais e planos de fortalezas
próximas para diagnóstico. O exportador cria um arquivo novo de 83.204 bytes,
recusando sobrescrever arquivos existentes. Não abre um mundo ativo e não muda
inventários, configurações ou arquivos da referência. A comparação aceita
somente columns válidos do protocolo 84; tamanho incorreto é erro.

O relatório separa IDs, metadata, biomas e luz, apresenta as primeiras oito
coordenadas diferentes e retorna exit 2 quando os columns diferem. Um retorno
0 significa igualdade com **aquele arquivo fornecido**, não certificação
vanilla. A proveniência da referência é declarada `operator_supplied_unverified`
e `certified_vanilla_parity` permanece false. Também podem ser comparados os
geradores `flat`, `terrain`, `biomes`, `underground`, `nature`, `landscape` e
`climate`. Não há alegação de que uma referência informe sua seed corretamente.

Para concluir a equivalência pedida, ainda é necessário implementar os algoritmos
do MCPE 0.15.10 e comparar chunks de mundos originais documentados, nas duas
dimensões, em múltiplas seeds e coordenadas, incluindo população/estruturas e
bordas. O PocketMine API 2 indicado pelo operador usa Simplex próprio e não
contém gerador de fortalezas. Glowstone/Muqsit são alternativas para Java;
nenhuma dessas fontes comprova igualdade com o MCPE.

## Validação

Testes Rust cobrem streams do LCG, seeds negativas/extremas, bordas negativas,
columns/bioma/luz, variedade de terreno, todas as famílias de peças, colisões e
conectividade, blocos reais de baús/spawners, spawn em cavidade, persistência e
ausência de reposição de loot. `scripts/nether_smoke.py` verifica o servidor
protocolo 84, estruturas, exportação/comparação e reinício. Os testes sintéticos
não substituem comparação com mundos originais ou homologação no iPhone.

A build release nativa foi exercitada nesta revisão. O empacotador local recusou
corretamente os binários da máquina cloud por exigirem glibc posterior a 2.36;
um pacote Linux portável precisa ser construído no ambiente Bookworm do fluxo
oficial. Os avisos MIT foram gerados e conferidos, mas isso não equivale a uma
nova imagem Docker ou pacote portável homologado nesta revisão.
