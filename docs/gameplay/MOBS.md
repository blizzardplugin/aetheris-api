# Criaturas nativas da MCPE 0.15.10

## Situação atual — b525c0a

Domesticação/criação/tosa, montaria/equipamento, navegação/ataques e a continuação de enderman/aldeias/portas/explosões estão implementadas nos respectivos contratos. [Ecologia atual](ECOLOGY.md), [equipamento de equinos](EQUINE_EQUIPMENT.md), [matriz de mecânicas](ITEMS.md) e [formatos atuais](../storage/FORMATS.md) prevalecem sobre as ausências da primeira entrega abaixo.

AESM0010 protege os estados de ecologia e suas combinações; Anvil=21/ItemFrame=22 permanecem, EndermanPickup/EndermanPlace/MobDoor usam 23/24/25. UI/metadados/gestos e equivalência integral de IA no iPhone continuam sem homologação. Cura de zumbi-aldeão está implementada no [contrato de interações](LEGACY_INTERACTIONS.md). Saúde/absorção decimais, predação/fuga, comportamento à distância, repouso de morcegos, drops e física foram ampliados no [contrato de precisão](SPECIES_BLOCKS_COMBAT_PRECISION.md). AESM0015 protege os campos novos; comércio/bosses posteriores continuam fora do alvo nativo escolhido.

O [estado atual consolidado](../STATUS_ATUAL.md) e o [relatório de validação](../validation/gameplay-completion.json) identificam o que foi executado nesta revisão.

## Registro histórico da primeira entrega

As descrições de ausência, schemas e resultados nesta seção pertencem à etapa original; não são o roteiro atual. Consulte os contratos vinculados acima para as ampliações publicadas.

**Continuação da etapa histórica:** [Montaria, navegação e combate](MOBILITY_AND_COMBAT.md)
substitui as pendências de montaria e ataques listadas nesta revisão histórica.
Abaixo fica o contrato da primeira entrega de criaturas; resultados de
`validation/mobs.json` correspondem àquela fonte. AESM0005 e os testes daquela etapa
são registrados separadamente em `validation/mobility.json`.


Registro da implementação local original sobre `d90a09c`, antes da autorização atual de publicação.
O alvo continua sendo protocolo 84, com altura de mundo de 128 blocos. Não há
IDs, modelos, pacotes de comércio ou barras de boss de versões modernas.

## Escopo e limite do cliente

O operador escolheu **somente recursos nativos da 0.15.10**. O comércio de aldeões
com janela e os bosses Wither/Ender Dragon são posteriores a esse cliente e não
fazem parte desta entrega. Não foram substituídos por comandos ou modelos de
outras criaturas. Aldeões continuam entidades sem comércio. Para acrescentar
esses recursos futuramente, será necessário mudar o alvo de cliente/protocolo ou
aprovar uma extensão distinta; nenhum dos dois foi feito.

A referência consultada é [PMMP API 2.0.0, revisão
65274c89ccbe3708e364b063b8c178c6a2ae452d](https://github.com/yToqst/PMMP-API-2.0.0-MCPE-0.15.10-/tree/65274c89ccbe3708e364b063b8c178c6a2ae452d).
`network/protocol/Info.php` identifica protocolo 84; `entity/Ageable.php` usa
índice 14/byte; Sheep e Slime usam 16; Ocelot usa CatType 18. `Tameable.php` é
uma interface vazia, e Wolf não implementa domesticação. Essa referência não
oferece uma IA completa a portar. A implementação Rust é independente; nenhum
código PHP foi incorporado ou executado.

## Operações implementadas

- Lobos: ossos para tentativa de domesticação, carne para curar, tintura para
  coleira e mão vazia para alternar entre seguir e ficar sentado.
- Ocelotes: peixe cru (dados 0/1) para domesticação; gatos possuem variante 1..3,
  cura por peixe e ordem de seguir/sentar com mão vazia.
- Cavalo/burro/mula: tentativas com mão vazia, dono persistente e cura por
  alimento. Este é um contrato de interação limitado; montaria, temperamento e
  gestos vanilla de domar montado **ainda não estão implementados**.
- Dono usa UUID **e domínio de autenticação**, nunca o ID reutilizável da conexão.
  Outro jogador não pode sentar, alimentar ou tingir a companhia de um dono
  diferente. Em `legacy_local`, a identidade continua autodeclarada: domesticação
  não autentica uma conta nem elimina a possibilidade de impersonação desse modo.
- Companhia segue o dono visível entre 2 e 24 blocos; sem dono online, além desse
  raio ou sem linha de visão, espera. Não força carregamento nem teleporta entre
  paredes/chunks. Sentar impede movimento voluntário e defesa automática.
- Criação das seis espécies anteriores é preservada. Lobos, gatos, cavalos e burros também aceitam alimento de reprodução depois de curados. Filhotes
  herdam o dono do primeiro pai, possuem colisão reduzida e não soltam loot/XP.
  Mulas permanecem estéreis: alimento só cura se houver dano. Cruzamento de
  cavalo com burro para gerar mula ainda não é implementado.
  Crescimento 24.000 ticks, janela 600 e intervalo 6.000 continuam limitados.
- Ovelhas: tintura em 16 cores, tosa adulta uma vez por ciclo, 1..3 lãs físicas
  da cor certa e desgaste de tesoura em survival. Lã só volta após pastagem real
  de grama residente, sujeita a veto. Morte de ovelha tosada não produz outra lã.
  Filhote herda uma das cores dos pais; a mistura de tinturas vanilla não é
  reproduzida.
- Coguvacas adultas: tosa gera cinco cogumelos vermelhos e converte em vaca uma
  única vez. O mesmo EID é removido/reanunciado para atualizar o tipo no cliente.

Tentativas de domesticação usam PRNG determinístico por EID/contador persistido:
1/3 para lobo/gato, 1/5 para equinos. Reconectar não reinicia a tentativa;
saturação do contador recusa novas tentativas sem consumo. A probabilidade de
jogo não constitui um mecanismo de segurança.

## Comportamentos por espécie

| Espécie | Comportamento implementado nesta revisão | Limite conhecido |
| --- | --- | --- |
| Creeper | fusível de 30 ticks, recuo diante de gato/ocelote, explosão com dano/linha de visão e lote de blocos frágeis | sem variante carregada; resistência/loot de explosão conservadores, não algoritmo vanilla |
| Lobo | neutralidade, retaliação, companhia, ataque a esqueletos e defesa de ameaças recentes ao dono | sem pathfinder completo; visual de coleira/sentar/domesticação não transmitido sem layout legado confirmado |
| Pigzombie | neutralidade e retaliação de grupo próximo após dano confirmado | sem coordenação/pathfinding vanilla completo |
| Enderman | neutralidade, dano por água/chuva e busca de até seis posições secas/livres com chão residente | sem furto de blocos, aggro por olhar ou teleporte vanilla completo |
| Aranha | neutra durante o dia, ataque à noite ou retaliação após agressão | sem escalada de paredes |
| Aranha de caverna / husk / wither skeleton | efeitos de ataque somente após dano confirmado | não aplica efeito quando um plugin veta o dano |
| Esqueleto / stray | flecha real; stray carrega lentidão no projétil | algoritmos balísticos e seleção de arma simplificados |
| Bruxa | poções arremessadas de lentidão/veneno, com cooldown e cota de entidades | sem seleção e consumo defensivo completo de poções |
| Iron golem / snow golem | seleção limitada de hostis; dano de golem e bolas de neve reais | sem construção/reputação/população de vila; bola de neve só fere blaze |
| Slime / magma cube | tamanho persistente, colisão/vida por tamanho, divisão em 2..4 menores com cota | novos spawns mantêm tamanho médio; saltos/geração/tabelas não são vanilla integrais |
| Lula | flutuação na água, sufocamento em terra | sem navegação aquática completa |
| Mortos-vivos / criaturas do Nether | queimadura solar das espécies apropriadas; imunidade ao fogo das espécies implementadas | equipamento humanoide foi acrescentado por automação; regras atuais em [REDSTONE.md](REDSTONE.md) |
| Morcego / ghast / blaze | mantém voo e IA limitada existente | bolas de fogo/rajadas foram acrescentadas na [continuação de combate](MOBILITY_AND_COMBAT.md); paridade integral continua não certificada |

**O marco amplo “todos os comportamentos de todas as espécies” permanece PARTIAL.**
Não confundir a existência de um ID/ovo com a implementação de toda a criatura.

## Consistência, plugins e persistência

Todos os consumos usam cópias dos 36 slots. Antes de mudar dono, lã, vida,
ferramenta, item físico ou tipo, o host valida fase/vida/visibilidade/alcance,
quota de ações, posição e capacidade. `EntityInteractEvent` nativo expõe
Tame/Heal/Sit/Dye/Shear além de Feed/Milk/Stew; falha de listener é veto. As
alterações de inventário passam pelo evento WASM kind 6, ação Animal=12.
Os novos discriminantes do enum nativo Rust podem exigir atualizar matches
exaustivos em extensões nativas; o layout binário WASM existente foi preservado.
Ações sem diferenças de slots (sentar e interações criativas) usam o veto nativo;
não há hook WASM dedicado para todas as decisões de mob.

Pastagem e destruição por creeper usam o lote já existente de alterações de
blocos e seus vetos nativo/WASM, causas aditivas **Graze=19** e
**MobExplosion=20** no kind 8. Veto de bloco não veta automaticamente dano a
entidades: são decisões independentes com eventos próprios. A explosão atual
remove apenas a lista limitada de blocos frágeis e **não produz drops desses
blocos**; contêineres e blocos duros são preservados. Isso difere das tabelas de
resistência/coleta vanilla e não é anunciado como explosão vanilla completa.
Snow golem não causa
melee de quatro pontos; usa projétil sem dano, exceto contra blaze.

Teto global continua em 1.024 entidades. Tosa sem espaço não consome tesoura nem
marca lã como removida. Divisão/loot sem cota adia remoção do mob, como o caminho
anterior de morte. Ameaças para defesa são um cache limitado a 1.024 donos e
200 ticks, não uma fila ilimitada; reiniciar limpa esse cache transitório.
Nenhuma decisão usa I/O de disco no tick.

`StoredEntity.mob` grava dono, lã, retaliação, fusível e tamanho junto com chunks
e inventário no journal existente. **AESM0004** impede leitores antigos de
ignorar os campos novos; AESM0001/2/3 continuam legíveis. Versão antiga com campos
novos ou checksum inválido falha fechada. Tempo offline/chunk ausente não avança
IA nem timers. Faça backup integral com servidor parado antes de atualizar; para
rollback de binário, restaure o backup integral, sem apagar só simulation.aesm.

## Verificação e pendências

`scripts/mobs_smoke.py` utiliza UDP/RakNet/protocolo 84 real com cliente sintético,
reinício e módulo WASM que veta consumo Animal=12. A fixture caminha dentro do
orçamento survival e agrupa ACKs em até 64 registros/20 ms, com flush ao ficar
ociosa; o modo padrão dos outros clientes de teste permanece inalterado. Dois
testes UDP adicionais conferem agrupamento, deduplicação, teto e flush. O cenário
exige zero datagramas limitados por taxa e não aumenta a cota de 100 pacotes/s do
servidor. Testes de unidade cobrem dono,
vetos/falhas, capacidade, duplicação, lã, criação, timers, fusível e ataques.
Resultados executados são registrados em `docs/validation/mobs.json`.

Tosa visual (bit 0x10 junto à cor no índice 16), modelos/variantes e interações no
iPhone original ainda exigem captura e inspeção: **NOT VERIFIED**. O índice/cor
base vem da referência; o bit de tosa não é demonstrado pela implementação PHP
consultada. Não são enviados campos modernos/índices de dono ou coleira não
confirmados. Benchmarks, Windows e Docker desta revisão: **NOT MEASURED / NOT
VERIFIED**, salvo evidência específica posterior. O modo de autenticação, os
TOMLs e os volumes do operador não foram substituídos.
