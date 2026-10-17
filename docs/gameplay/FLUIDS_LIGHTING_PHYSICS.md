# Líquidos, iluminação e colisões — continuação local

Integração atual: esta etapa foi conciliada com `5b40850` e recebeu autorização de publicação junto da migração histórica. Os resultados e notas “sem publicação” abaixo registram a entrega local anterior. Evidência atual em [historical-integral.json](../validation/historical-integral.json).

Base Aetheris: `7716cefaf29abbe1fbcf1db39c7faa102d572de0`.
Referência consultada: [PocketMine API 2.0.0 / MCPE 0.15.10](https://github.com/yToqst/PMMP-API-2.0.0-MCPE-0.15.10-), commit `65274c89ccbe3708e364b063b8c178c6a2ae452d`.
O repositório da referência contém um ZIP; as fontes PHP foram inspecionadas no `PocketMine-MP.phar` desse arquivo, sem executar o runtime PHP distribuído. Consultados `block/Liquid.php`, `Water.php`, `Lava.php`, `Torch.php`, `Fence.php`, `Thin.php`, `StoneWall.php`, `Slab.php`, `Stair.php`, `Door.php`, `Trapdoor.php`, `entity/Entity.php`, `Living.php`, `level/Level.php` e `utils/Binary.php`.

Esta entrega permanece no workspace: sem commit, push, PR, envio de imagem ou implantação. As notas históricas de publicação em outros documentos não autorizam publicar esta atualização.

## Líquidos e natação

A base já implementava água e lava no scheduler compartilhado: água a cada cinco ticks, lava a cada trinta; níveis laterais um/dois, queda, retração, caminho preferencial, mistura em obsidiana/pedregulho/pedra e interação com fogo. Fontes infinitas só regeneram água, entre pelo menos duas fontes com apoio sólido ou outra fonte abaixo. Lava não cria fontes. Filas e cotas existentes, eventos de alteração de blocos, baldes conservativos e journal foram preservados.

O movimento survival agora consulta o volume do corpo, incluindo sobreposição com líquidos fora da célula dos pés. Água e lava permitem ascensão, reiniciam a referência de salto e interrompem o acúmulo de dano de queda. O controle de natação permanece no movimento do cliente, validado pelo servidor: custo de crédito equivalente a até 5,6 blocos/s horizontais e 4 verticais na água; 2 e 2,4 na lava, respeitando configurações mais restritas e o burst finito já existente. Não há nova reserva de crédito por pacote, nem liberação de voo fora do líquido. Os custos e colisões são verificados de novo após callbacks de movimento.

Correntes de água amostram o corpo, normalizam os vetores históricos e aplicam aceleração de 0,014 e amortecimento de 0,8 por tick. O deslocamento passa pelos mesmos eventos nativos/WASM, cotas, colisões de percurso e atualização de posição. Correntes não deslocam passageiros independentemente do veículo. Impulsos de combate aplicam arrasto 0,8 na água/0,5 na lava e gravidade reduzida no líquido. A gravidade e a intenção de subir da natação comum continuam nos movimentos do cliente; não se injeta um teleporte ascendente automático.

Respiração verifica a altura dos olhos em relação ao nível real da água. Água rasa abaixo dos olhos não consome oxigênio. Mantém o orçamento de 300 ticks e o efeito de respiração aquática da Aetheris; a atualização DATA_AIR usa short LE no índice histórico 1, enviada periodicamente e ao recuperar o ar. Lava, combustão e resistência ao fogo usam os danos/eventos já existentes.

## Luz lateral e tochas

Os dois canais de nibbles dos chunks são atualizados: céu e emissão. Há propagação em seis direções, atenuação, remoção, fontes concorrentes e junções de chunks, inclusive coordenadas negativas e vizinhos carregados depois. Fontes opacas também emitem. Tochas seguem o nível 15 observado nesta referência específica do PocketMine; não é uma afirmação de paridade com todas as versões vanilla. Lava/fogo/glowstone/lâmpadas e demais emissores existentes usam a mesma tabela nas consultas agrícolas.

O trabalho é incremental: até 4096 células por mundo/tick e 65536 posições únicas na fila. Uma varredura dos chunks residentes recupera transbordamento; metade do orçamento fica disponível para carga/reconstrução. Não se gera nem carrega terreno para propagar luz. Uma cópia de 16 KiB por chunk mantém a luz vertical direta separada da lateral e entra na cota do cache. Carga/evicção reavaliam fronteiras; a reconstrução remove luz importada sem emissor residente.

Revisões de chunk incluem alterações de luz, portanto compressão e gravação não reutilizam snapshots antigos. Atualizações para jogadores são agrupadas a cada vinte ticks e usam o fluxo de chunks e a cota de envio existentes; continuam pendentes ao mudar o centro da visão. Um chunk em atualização continua disponível para interações. Reenvios de luz durante login ficam em uma fila separada até o spawn; não prolongam a fila de carregamento inicial. Mudanças apenas de metadata preservam a luz lateral e não reiniciam sua propagação. Luz é derivada: reinicialização reconstroi os campos a partir do terreno, sem novo formato de journal. Grandes volumes de alterações podem levar vários ticks para convergir; o limite de trabalho é intencional.

Tochas podem ser colocadas no chão e nas faces laterais, com orientação histórica e verificação de suporte. Remoção do apoio ou lavagem por líquido usa a transação/evento já existente e produz um único item. Quebra manual normaliza o item para metadata zero. Uma tocha vetada não é removida nem gera drop.

## Colisões

Movimento e raios consultam as mesmas formas com vizinhos residentes: cercas, cercas do Nether, paredes, barras e painéis. Braços seguem conexões, inclusive entre chunks, sem preencher os cantos diagonais. Cercas/paredes/portões mantêm altura de 1,5 bloco para apoio, entidades e raios, mesmo quando a consulta está no voxel superior. As formas já existentes de portas com dobradiça, alçapões, escadas, lajes, baús e pistões são preservadas.

Há formas adicionais para cama, bolo com fatias removidas, suporte de poções, caldeirão oco, funil e bigorna. Cercas/paredes/painéis podem ser colocados pelo caminho normal; a validação contra jogadores usa as conexões reais. Ausência de chunk não cria vizinhos fictícios nem carrega terreno na consulta.

O escopo não certifica física vanilla integral: cantos compostos de escadas, todas as regras de escalada/atrito de blocos e todas as interações de entidades não são declarados completos. Animação, gestos de natação, bolhas de oxigênio e aparência da luz no iPhone original precisam de validação visual. Formas de conexão usam união de braços em vez do único AABB largo de algumas classes PHP históricas.

## Validação

`cargo test --locked --workspace` cobre os casos novos de luz, superfícies, correntes, apoio e veto de movimento, além das regressões existentes. `scripts/fluid_physics_smoke.py` valida pela rede pacotes reais de chunks: luz da tocha, remoção sem luz residual, fonte central regenerada e persistência após novo processo, subida survival, recusa de teleporte e metadata de oxigênio. O cenário foi adicionado a `scripts/check.sh`. `scripts/mechanics_smoke.py` e os testes de `world::water` continuam exercitando lava/misturas e ausência de fontes infinitas de lava.

Os goldens completos originais de nature-v1 e landscape-v1 foram preservados e conferidos em fixtures imutáveis; os testes de transmissão comparam terreno/metadata/heightmap/biomas separadamente dos canais de luz dinâmicos. Nenhum hash esperado da geração foi trocado.

Evidências da execução atual e suas limitações ficam em `docs/validation/fluids-lighting-physics.json`. A falha preexistente de `scripts/mobs_smoke.py` foi corrigida na fixture: a aproximação usa a posição de spawn informada pelo servidor e um orçamento proporcional à distância, limitado a 512 passos, com verificação após o último movimento. Mantém os limites de movimento do servidor e todas as assertivas de domesticação, tosa, persistência e veto. `scripts/mobs_fixture_test.py` cobre alvo distante em movimento, spawn fora da origem e bloqueio por correções do servidor; faz parte de `scripts/check.sh`.

Após a correção da fixture, `bash scripts/check.sh` completo terminou com exit 0: 565 testes Rust do workspace, 11 parsers SDK, os três testes novos da fixture e todos os cenários funcionais passaram. Evidência em `docs/validation/fluids-lighting-physics.json`. Nenhuma publicação Git foi feita.
