# Crafting e fundição — integração histórica

Esta entrega amplia o livro para **469 receitas de crafting e 27 de fornalha**, no protocolo 84/MCPE 0.15.10. São 496 entradas anunciadas no login. As 161 receitas publicadas em bfc267d foram preservadas, inclusive ordem e UUIDs; a menção anterior a 141 estava desatualizada. Integração com a publicação de livros/mapas/molduras, autorizada para publicação no Git.

## Cobertura e referência

Referência indicada pelo operador: [PMMP API 2.0.0](https://github.com/yToqst/PMMP-API-2.0.0-MCPE-0.15.10-), commit `65274c89ccbe3708e364b063b8c178c6a2ae452d`. O recurso `src/pocketmine/resources/recipes.json` contém 313 definições shaped/shapeless. Todas estão representadas após normalização, com teste de cobertura por ingredientes, forma, resultado e recipientes devolvidos. Há 250 definições adicionais após eliminar 63 definições idênticas às já disponíveis. Somam-se oito receitas complementares e 50 reparos de equipamentos ao prefixo publicado de 161, totalizando 469; o mapa vazio já publicado não é anunciado duas vezes.

O catálogo numérico está em `crates/aetheris-game/src/recipes_015.json`, com índice original, proveniência, hash e correções. Não executamos PHP nem incorporamos os mecanismos de transação da referência. O importador confere o SHA-256 do recurso antes de gerar/comparar os fatos:

```bash
python3 scripts/import_legacy_recipes.py /caminho/recipes.json --check
```

Normalizações explícitas:

- Uma unidade por célula ocupada; o recurso repete a quantidade agregada em algumas grades de compressão.
- Bordas vazias removidas; metadado negativo vira wildcard `65535`, aceitando somente variantes válidas do catálogo.
- Beterraba usa o item 457, em lugar do bloco de plantação 244.
- Botões usam metadado de inventário zero; maçã encantada usa o ID dedicado 466, metadado zero.
- Bolo preserva os três baldes vazios como resultado adicional.

As receitas cobrem ferramentas/armaduras, blocos de construção e decoração, mecanismos/redstone, transporte, alimentos, corantes, lã e estações disponíveis nesse recurso. Complementos: bloco de slime e desmontagem, laços, vara com cenoura, vagões com baú/TNT/funil, armadura de couro de cavalo e mapa vazio. Produzir um item não certifica todas as outras funções desse item.

## Crafting autoritativo

O servidor valida UUID, tipo, janela, ingredientes reais, resultado e espaço antes de consultar os listeners e confirmar a cópia do inventário. Grades compactas, 2×2 e 3×3 aceitam translação e espelhamento horizontal. Shapeless usa multiconjunto; requisitos de metadado exato são resolvidos antes dos wildcards. Madeiras diferentes podem participar da mesma receita quando ela permite wildcard.

Receitas maiores que 2×2 ou shapeless com mais de quatro ingredientes exigem uma bancada existente, carregada e a até sete blocos. Fechar a interface revoga o contexto. Ingredientes personalizados são consumidos pela identidade real, incluindo nome/encantamentos, propriedades e NBT adicional; declarar a variante base não consome silenciosamente outra identidade.

Todos os resultados e recipientes devolvidos precisam caber. Pilhas são divididas pelo limite real de cada item; os três baldes do bolo ocupam três slots. A proposta pode informar somente o resultado principal ou o multiconjunto completo anunciado; os recipientes são calculados pelo servidor em ambos os casos. Quantidades, tags ou recipientes forjados provocam rollback integral. Replay sem ingredientes não cria itens.

Reparos combinam duas unidades do mesmo equipamento, somam a durabilidade restante e acrescentam 5% da durabilidade nominal, limitando ao máximo. O servidor calcula o desgaste final; o resultado perde nomes e encantamentos, conforme reparo simples de crafting. O resultado anunciado sem desgaste não autoriza o cliente a escolher o desgaste da operação. A bigorna mantém seu fluxo separado.

## Fornalha e XP

Uma fundição leva **200 ticks**. Entrada, combustível e resultado são confirmados juntos quando ocorre uma alteração de itens; veto nativo/WASM de `WorldTransaction` mantém também o progresso anterior. Saída cheia/incompatível impede consumir combustível novo. Sem combustível, o progresso válido recua dois ticks por atualização; entrada inválida ou saída bloqueada zera o progresso. Trocar ID/metadado da entrada zera o progresso em transferências manuais e automáticas.

| Entrada → resultado | XP por item |
| --- | ---: |
| Pedregulho → pedra; areia normal/vermelha → vidro | 0,1 |
| Minério de ouro → ouro; diamante → diamante; esmeralda → esmeralda | 1 |
| Minério de ferro → ferro; redstone → pó | 0,7 |
| Troncos das seis madeiras → carvão vegetal | 0,15 |
| Minério de lápis-lazúli → corante azul; quartzo → quartzo; cacto → corante verde | 0,2 |
| Bloco de argila → terracota | 0,35 |
| Netherrack → tijolo do Nether; tijolos de pedra → rachados | 0,1 |
| Porco, vaca, galinha, coelho, carneiro, peixe/salmão e batata → alimento cozido | 0,35 |
| Argila → tijolo | 0,3 |
| Cogumelo vermelho → corante vermelho, receita do CraftingManager histórico | 0,1 |

As 27 entradas incluem salmão `349:1` e o alias histórico `460:1 → 463:1`. O recurso declara equivocadamente metadado zero para esse alias; usamos a variante já válida no catálogo Aetheris. Peixe tropical/baiacu não são fundidos. O antigo caso de minério aceso 74 foi removido da tabela interna e não é anunciado por não ser item admitido no catálogo; minério 73 continua disponível. Esponja molhada e receitas de versões posteriores não são introduzidas nesse catálogo 0.15.10.

Combustíveis incluem carvão/vegetal (1600 ticks), bloco de carvão (16000), madeiras/derivados da tabela histórica (300), mudas/gravetos (100), laje de madeira (150), ferramentas de madeira (200), vara de blaze (2400) e balde de lava (20000). Lava deixa balde vazio. Trilho ativador 126 deixa de ser aceito incorretamente como madeira.

O XP é concedido ao jogador survival **somente após retirar o resultado por uma transferência manual autorizada**. Coleta parcial considera apenas a quantidade retirada; propostas incompletas, antigas, repetidas ou vetadas não concedem XP. Frações usam arredondamento probabilístico legado: `piso(quantidade × XP)` mais um ponto com a probabilidade da fração restante, calculado com inteiros em milésimos. O nível/barra é sincronizado pelos atributos legados.

A regra é por resultado retirado, sem banco de XP de fornalha de versões modernas. Funis e vagões não concedem XP nem deixam um saldo para coleta posterior. Quebrar/recuperar o conteúdo ou transferi-lo de um baú não conta como retirada pela saída da fornalha. Criativo não recebe XP de fundição.

## Automação, limites e persistência

Inserção por cima alimenta somente a entrada; pela lateral, somente combustível. Extração por baixo obtém a saída ou o balde vazio do combustível, preservando minério e combustível não consumido. Os caminhos de funis, droppers e vagões respeitam os mesmos slots e vetos existentes.

A atualização mantém orçamento circular de 64 fornalhas por tick e catch-up máximo de 20 ticks por visita. Chunks descarregados pausam; retorno não simula tempo offline. Chamadas repetidas no mesmo tick não avançam duas vezes. Itens, queima, progresso e XP do jogador usam o journal conjunto existente. Não há novo formato de armazenamento; snapshots anteriores continuam legíveis. Um crash antes de um checkpoint durável pode reverter o lote pendente inteiro, conforme o contrato do journal.

O livro permite até 1024 entradas combinadas e mantém o limite geral de pacote. CraftingData usa tipos 0/1 para crafting e 2/3 para fornalha, inclusive entrada com ID/metadado empacotados historicamente; resultados adicionais são limitados a três. CraftingEvent admite até nove ingredientes e quatro resultados, com rejeição de truncamentos/excedentes antes da mutação.

## Validação

`bash scripts/check.sh` inclui os testes de cobertura das 313 definições, validade/conservação de todas as 469 receitas, variantes, reparo, baldes/espaço, bancada, vetos, 27 entradas de fundição e XP fracionário, combustível, faces de automação, persistência e pausa/catch-up. `scripts/crafting_smelting_smoke.py` usa serialização Python independente e UDP real para livro, crafting, bolo, reparo, fundição survival, XP parcial/replay, veto WASM e reinícios. Suíte oficial completa aprovada: **579 testes Rust, 11 parsers SDK, 42 testes Python e todos os cenários funcionais**, fmt, Clippy, release e guests WASM. Os resultados da entrega local anterior estão em [crafting-smelting.json](../validation/crafting-smelting.json). A integração sobre 5b40850 passou no runner completo e na confirmação final de 686 testes Rust, 16 parsers SDK e 42 testes Python: [historical-integral.json](../validation/historical-integral.json).

A interface e os gestos do iPhone original permanecem **NOT VERIFIED**; os testes sintéticos não certificam a UI nem paridade integral com o executável proprietário. Eventos especializados `FurnaceBurn/FurnaceSmelt` não são adicionados; a decisão usa os eventos transacionais existentes. Sem nova alegação de desempenho sob carga ou homologação Docker. Os números da suíte de 579 testes são da entrega local anterior; a validação integrada está em [historical-integral.json](../validation/historical-integral.json).
