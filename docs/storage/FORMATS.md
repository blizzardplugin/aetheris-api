# Formatos de persistência e atualização

Contrato consolidado do código de `b525c0a`; a autoridade é o codec de `crates/aetheris-storage`. Campos tipados, comprimentos, CRCs, limites e referências são validados antes de aplicar estado. Arquivo corrompido não vira mundo/inventário vazio. CRC detecta corrupção, não autentica um escritor local.

| Envelope | Formatos aceitos | Escrita atual |
| --- | --- | --- |
| Chunk | AECH0001 | AECH0001, terreno em colunas históricas 16×16×128 |
| Inventário | AEIN0001..0009 | Formato necessário aos campos: vitais, encantamentos, nome, RepairCost e propriedades tipadas; 0006 quando há propriedades; 0007 para NBT inline; 0008 para referência externa; 0009 para saúde decimal |
| Contêineres | AECT0001..0007 | 0007 para referência externa; 0006 para NBT inline; 0005 quando há propriedades; formatos anteriores conforme os campos presentes |
| Journal | AETX0001..0009 | 0009 quando há saúde decimal; 0008 quando inventários referenciam NBT externo; 0007 para NBT inline; formato necessário ao lote; snapshot de simulação e contêineres conservam seus próprios envelopes |
| Simulação | AESM0001..0015, com validação semântica | 0015 para saúde/absorção decimais e morcego em repouso; 0014 para origem dimensional de mapas/cooldown de entidades; 0013 reúne cura, anzol, mapas congelados e variantes/montarias históricas; formatos anteriores conforme os campos necessários |


## Colisão histórica de versões AESM

Duas frentes usaram os números 8 e 9 antes da conciliação. O leitor atual preserva os dois caminhos **sem combinações ambíguas**:

| Versão | Publicada em 55c83e6 | Entrega local anterior à conciliação |
| --- | --- | --- |
| AESM0008 | Semente de encantamento, RepairCost, pesca e flags estendidas de flecha | Bloco carregado de enderman, estado de aldeão/quebra de porta e fila de fechamento |
| AESM0009 | Biblioteca de livros/mapas e propriedades tipadas | Placas e prazos históricos longos |
| AESM0010 | Conciliação atual: comporta os dois conjuntos de campos | Destino do upgrade nativo e das conversões offline |

Estado que exige extensões das duas frentes sob 8/9 é recusado, mesmo com CRC válido. Arquivos antigos sem essa combinação continuam legíveis. Formatos 1..7 também são lidos conforme os requisitos semânticos do payload; o leitor não aceita qualquer estado só porque o cabeçalho é reconhecido.

`aetheris-cli world migrate --format aetheris` valida e recupera exclusivamente a cópia, reescrevendo seu snapshot como AESM0010, AESM0011, AESM0012, AESM0013, AESM0014 ou AESM0015 quando necessário. O escritor normal pode escolher um formato anterior quando o estado não exige as extensões novas. O upgrade preserva páginas, pixels, propriedades, inventários, custódias e prazos; isso não implica conversão de todo NBT estrangeiro.

## Durabilidade e rollback

O redo journal reúne terreno, simulação, inventários e contêineres. Recuperação antecede login/leitura de mundo. ACK RakNet não confirma fsync; crash antes do journal durável pode reverter o lote inteiro. Ensaios de interrupção de escrita não equivalem a falha física de energia/dispositivo.

Antes de atualizar, preservar backup integral com o servidor parado, incluindo configuração, diretórios de mundo e dados administrativos. Para downgrade, restaurar um backup compatível integral; não editar cabeçalhos/CRCs, apagar snapshots ou remover marcadores de migração incompleta. [Migração](../world/MIGRATION.md) e [contratos de inventário](../gameplay/INVENTORY.md).

Os resultados automatizados da conciliação estão no [relatório de bfc267d](../validation/migration-publication-review.json). Windows nativo, mundos reais do operador e falhas físicas de armazenamento seguem com aceitação própria.

AESM0011 conserva Slapper (inclusive mochila completa), spawners, atributos de entidades, identidade histórica/mapas remapeados e dados de plugins. Propriedades novas ocupam 811 bytes, mantendo os 297 anteriores e NBT adicional com comprimento/cauda validados. A presença desses campos em um envelope antigo é recusada mesmo com CRC recalculado. Novos contratos em [MIGRATION.md](../world/MIGRATION.md); evidência em [historical-integral.json](../validation/historical-integral.json).

AESM0012 amplia o estado histórico com biblioteca NBT por conteúdo e índice de extensões, campos de tiles, FallingSand 66 e XP explícito de XPOrb 69. Os registros de propriedade de 827 bytes acrescentam a chave de 16 bytes aos 811 anteriores. AEIN0008/AECT0007/AETX0008 selecionam esse layout; referências exigem documento íntegro no snapshot da mesma transação. O upgrade nativo conserva AESM0012 e não o reetiqueta como AESM0010. Continuação validada em [historical-completion.json](../validation/historical-completion.json).

AESM0013 protege o contador de cura (1..6000 ticks, somente zumbi-aldeão 44), a família preservada de aldeão infectado e o contador de impulso do anzol (até oito ticks de mob). Esses campos podem coexistir com todas as extensões anteriores. Cabeçalhos antigos com cura/impulso ativos ou família infectada são recusados, inclusive com CRC recalculado; upgrade mantém 13. Ausência dos campos conserva a seleção do formato anterior necessário. [Interações](../gameplay/LEGACY_INTERACTIONS.md).

AESM0013 acrescenta `MapDocument.locked` e `LegacyEntityState.variant/riding` e o vínculo de lançador jogador ainda sem conexão (`owner=0` com UUID/domínio), com defaults que preservam os formatos anteriores. Valida espécie, ocupação, existência, ciclos e profundidade de montarias. O raster congelado não é redesenhado sobre outro mundo; variantes usam metadados nativos. Alterar o header para uma versão anterior, mesmo recalculando CRC, é erro. A migração de dimensões produz journals separados e marcadores de publicação em cada mundo; contrato em [MIGRATION.md](../world/MIGRATION.md).

## Custódia dimensional

AESM0014 acrescenta `MapDocument.dimension` (opcional, somente 0/1) e `StoredEntity.portal_cooldown` (0..300). Defaults preservam arquivos antigos. O mínimo semântico impede reetiquetar campos ativos como formatos anteriores, mesmo com CRC recalculado. Upgrade conserva 14; as duas extensões integradas de AESM0013 coexistem.

`dimension.aerd` contém `AERD0001` + dimensão u8; é uma associação imutável de save. `traveler_<identidade>.aetr` encaminha a custódia de jogador para mundo/posição/modo válidos. Ambos entram no manifesto de backup versão 4 (leitor mantém 1..3).

**AETR0001** é o redo de dois mundos: `pending.aetr` na origem e `incoming.aetr` no destino, limitados a 96 MiB, com CRC, caminhos canônicos, hashes de estado e os dois lotes completos. Um coordenador exclusivo aplica a intenção idempotentemente antes de login/workers. Estado atual deve coincidir com o anterior ou posterior registrado; diferenças não são sobrescritas. Migração offline recusa intenções pendentes. Restaurar duplas exige todos os mundos do mesmo checkpoint parado; backup individual não cria atomicidade entre diretórios. [Configuração, recuperação e limites](../gameplay/DIMENSIONS_AND_PORTALS.md).

AESM0015/AEIN0009/AETX0009 preservam saldos decimais de saúde, absorção e repouso de morcegos. Valores canônicos, mínimos semânticos e journal são testados; [layout e atualização](../gameplay/SPECIES_BLOCKS_COMBAT_PRECISION.md).
