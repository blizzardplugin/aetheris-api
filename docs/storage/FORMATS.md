# Formatos de persistência e atualização

Contrato consolidado sobre `bfc267d`; a autoridade é o codec de `crates/aetheris-storage`. Campos tipados, comprimentos, CRCs, limites e referências são validados antes de aplicar estado. Arquivo corrompido não vira mundo/inventário vazio. CRC detecta corrupção, não autentica um escritor local.

| Envelope | Formatos aceitos | Escrita atual |
| --- | --- | --- |
| Chunk | AECH0001 | AECH0001, terreno em colunas históricas 16×16×128 |
| Inventário | AEIN0001..0006 | Formato necessário aos campos: vitais, encantamentos, nome, RepairCost e propriedades tipadas; 0006 quando há propriedades |
| Contêineres | AECT0001..0005 | 0005 quando há propriedades; formatos anteriores conforme os campos presentes |
| Journal | AETX0001..0006 | Formato necessário ao lote; snapshot de simulação e contêineres conservam seus próprios envelopes |
| Simulação | AESM0001..0010, com validação semântica | 0010 para ecologia, placas/prazos e suas combinações; caso contrário, formato necessário ao estado |

## Colisão histórica de versões AESM

Duas frentes usaram os números 8 e 9 antes da conciliação. O leitor atual preserva os dois caminhos **sem combinações ambíguas**:

| Versão | Publicada em 55c83e6 | Entrega local anterior à conciliação |
| --- | --- | --- |
| AESM0008 | Semente de encantamento, RepairCost, pesca e flags estendidas de flecha | Bloco carregado de enderman, estado de aldeão/quebra de porta e fila de fechamento |
| AESM0009 | Biblioteca de livros/mapas e propriedades tipadas | Placas e prazos históricos longos |
| AESM0010 | Conciliação atual: comporta os dois conjuntos de campos | Destino do upgrade nativo e das conversões offline |

Estado que exige extensões das duas frentes sob 8/9 é recusado, mesmo com CRC válido. Arquivos antigos sem essa combinação continuam legíveis. Formatos 1..7 também são lidos conforme os requisitos semânticos do payload; o leitor não aceita qualquer estado só porque o cabeçalho é reconhecido.

`aetheris-cli world migrate --format aetheris` valida e recupera exclusivamente a cópia, reescrevendo seu snapshot como AESM0010. O escritor normal pode escolher um formato anterior quando o estado não exige as extensões novas. O upgrade preserva páginas, pixels, propriedades, inventários, custódias e prazos; isso não implica conversão de todo NBT estrangeiro.

## Durabilidade e rollback

O redo journal reúne terreno, simulação, inventários e contêineres. Recuperação antecede login/leitura de mundo. ACK RakNet não confirma fsync; crash antes do journal durável pode reverter o lote inteiro. Ensaios de interrupção de escrita não equivalem a falha física de energia/dispositivo.

Antes de atualizar, preservar backup integral com o servidor parado, incluindo configuração, diretórios de mundo e dados administrativos. Para downgrade, restaurar um backup compatível integral; não editar cabeçalhos/CRCs, apagar snapshots ou remover marcadores de migração incompleta. [Migração](../world/MIGRATION.md) e [contratos de inventário](../gameplay/INVENTORY.md).

Os resultados automatizados da conciliação estão no [relatório de bfc267d](../validation/migration-publication-review.json). Windows nativo, mundos reais do operador e falhas físicas de armazenamento seguem com aceitação própria.
