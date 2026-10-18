# IA, drops, geometria e saúde fracionária

Entrega sobre `80b7823`, mantendo o protocolo 84 e os recursos nativos da MCPE 0.15.10. O contrato abaixo descreve comportamentos implementados; não certifica equivalência integral com o executável vanilla.

## Saúde e combate

A saúde autoritativa e a absorção usam unidades de **1/10000 de ponto**. O campo legado `health: u8` conserva o teto; `health_debt` armazena a diferença. Consumidores Rust devem usar `precise_health()` e `set_health()`, evitando atribuição direta ao teto. Morte tem teto e resto zero. Entradas negativas, NaN e infinitos são recusadas. A quantização acontece na aplicação do dano, depois das reduções; bônus não são elevados a pontos inteiros.

Afiação acrescenta 1,25 por nível; Ruína dos Artrópodes/Julgamento acrescentam 2,5 por nível nas espécies correspondentes. Crítico multiplica a parcela básica em 1,5 antes do bônus de encantamento. Sprint, montaria, água/lava, escada/vinha, teia e cegueira impedem o crítico aéreo. Armadura, proteção e resistência mantêm as frações. Absorção é consumida antes da saúde e ambos os atributos são sincronizados. Veneno respeita um ponto; fome respeita o piso da dificuldade; wither pode matar. Cura e regeneração preservam o saldo decimal.

A ponte de dano existente continua com `amount: u8`: o listener recebe o teto para compatibilidade. Se não mudar esse campo, o engine aplica o valor fracionário original. Uma alteração explícita escolhe o novo valor inteiro. Veto continua impedindo dano e efeitos associados. Snapshots Entity nos dois runtimes recebem o valor decimal; esta entrega não muda o layout dos eventos legados.

## Espécies e drops

- Lobos selvagens perseguem ovelhas/coelhos; jaguatiricas selvagens perseguem galinhas. Presas fogem e esqueletos evitam lobos. Ira e vínculos domésticos têm precedência. A busca usa apenas entidades residentes e colisão/visibilidade autoritativas, com seleção rotativa de até 32 agentes por tick e limite global de entidades já existente.
- Esqueletos recuam/contornam no alcance do arco; ghasts procuram alvos até 64 blocos e recuam a curta distância. Bruxas preservam o ciclo de poções e procuram distância. Coelhos saltam ao navegar; galinhas descem lentamente. Morcegos repousam sob teto residente, anunciam o metadado histórico 16 e despertam com dano, proximidade ou remoção do teto.
- Drops por espécie têm faixas limitadas, inclusive resultados zero. Saque afeta os drops comuns elegíveis. Raros dependem de abate por jogador onde aplicável; vara de blaze exige jogador. Carne pode sair cozida; cor de lã/tosa, bloco de enderman, sela e equipamento de equinos são preservados. Slimes grandes dividem sem gerar bolas; slimes pequenos podem dar zero a dois. Magma cubes menores não geram creme.

A sequência aleatória não pretende reproduzir a seed interna do cliente. Regras exatas de XP por contexto e toda a IA emergente vanilla não estão certificadas pelos testes desta entrega. Não há discos de música modernos nem novos modelos de bosses.

## Orientação e conexão

O codec UseItem preserva `fx/fy/fz` históricos, valida finitude/faixa para faces de bloco e mantém a posição autoritativa do jogador. Clique lateral acima do meio coloca slab/escada superior; clique inferior também. Duas slabs compatíveis se fundem em slab dupla. Feno/quartzo de pilar respeitam o eixo da face. Drops normalizam orientação e slabs duplas retornam duas unidades.

Escadas compõem cantos internos/externos por quadrantes, respeitando metade superior/inferior e peças de continuidade. Raycast, colisão e colocação usam a mesma geometria. Cerca/muro ligam ao eixo correspondente do portão; painéis não inventam ligação entre vidro e grade de ferro de famílias distintas. As regras existentes de portas e estruturas continuam em vigor.

## Física

Escadas/vinhas liberam subida dentro do orçamento de movimento; teias reduzem velocidade e reiniciam a altura de queda. Gravidade, arrasto aquático/lava e atrito distinguem entidades vivas e itens. Gelo, soul sand e slime afetam movimento; slime reflete velocidade descendente. Queda de jogador desconta salto ampliado, reduz dano no feno e considera slime/agachamento. A física é autoritativa e limitada às regiões residentes; não há extrapolação de terreno ausente.

## Persistência e atualização

AEIN0009 guarda saúde decimal após os seis bytes de vitais, com resto BE u16. AETX0009 transporta esses vitais no mesmo journal de terreno/entidades/contêineres. AESM0015 protege saúde decimal de entidades, absorção decimal de jogadores e repouso do morcego. Os escritores selecionam versões anteriores quando os campos novos não são necessários. Leitores preservam arquivos antigos; reetiquetar estado novo como formato antigo é recusado mesmo com CRC recalculado.

Faça backup com o servidor parado antes da atualização. Downgrade exige restaurar o backup integral compatível; nunca trocar apenas cabeçalhos. AEIN0009 usa registros de item com referência documental (893 bytes), mesmo sem NBT externo. Migração lê Health numérico fracionário onde o conversor já interpreta esse campo; não implica suporte a todo NBT estrangeiro.

## Verificação

Os testes cobrem dano fracionário repetido, armadura/absorção, efeitos, veto/alteração por plugin, recuperação do journal, downgrade, geometria, orientação, relações de espécies e drops limitados. O cenário `scripts/gameplay_precision_smoke.py` inicia processos reais, conecta dois peers protocolo 84, aplica Afiação I com espada de madeira contra armadura de diamante e confere saúde na rede e após reinício. Evidência final em [gameplay-completion.json](../validation/gameplay-completion.json).

Cliente original/iPhone, aceitação visual, Windows nativo e benchmarks de carga desta revisão permanecem **NOT VERIFIED / NOT MEASURED**. Uma execução sintética não homologa a interface original nem estabelece paridade universal.

## Referência histórica consultada

[Repositório PocketMine fornecido pelo operador](https://github.com/yToqst/PMMP-API-2.0.0-MCPE-0.15.10-), revisão de referência `65274c89ccbe3708e364b063b8c178c6a2ae452d`. Foram inspecionados os layouts e constantes de UseItemPacket, Entity/Living, Attribute e Bat no PHAR histórico, sem executar PHP nem incorporar sua implementação. Os hashes dos extratos de protocolo/combate consultados constam no relatório de validação. Semântica do servidor e testes são implementações Rust próprias; os extratos não comprovam por si só o comportamento de um cliente original.
