# Cura, anzol, placas e caldeirão — protocolo 84

Implementação nativa sobre `fcce89e`, mantendo MCPE 0.15.10. IDs, NBT, níveis do caldeirão e BlockEntityData foram conferidos na referência PocketMine API 2 fornecida, revisão `65274c89ccbe3708e364b063b8c178c6a2ae452d`. O PHP não foi incorporado nem executado. A referência não contém implementação completa de cura/tração; essas regras pertencem à simulação Aetheris, sem alegação de identidade com o executável proprietário.

| Interação | Comportamento |
| --- | --- |
| Cura de zumbi-aldeão 44 | Fraqueza + maçã dourada comum 322:0 inicia uma única conversão; survival consome uma maçã após os vetos. Remove fraqueza, aplica força e sorteia 3600..6000 ticks carregados. Camas/barras próximas podem acelerar sob orçamento limitado. Ao concluir, torna-se aldeão 15 com náusea, preserva o estado familiar anterior e devolve equipamento como itens físicos. Capacidade insuficiente adia a conversão. |
| Anzol 77 | Detecta contato ao longo do voo com itens, mobs, veículos e jogadores elegíveis. A boia acompanha o alvo; recolher aplica impulso em direção ao pescador e remove a boia. Mobs suspendem a navegação por até oito ticks para executar o impulso com colisões. Jogadores exigem PvP ligado, survival e a mesma identidade/conexão; criativo é imune. Desgaste: item 3, outro alvo 5, solo 2, peixe 1, vazio 0; Unbreaking segue a rotina existente. Tração não concede peixe ou XP. |
| Placas 323 → 63/68 | Colocação no chão/parede com orientação, suporte, consumo e drop corretos. Recebe quatro linhas via BlockEntityData 0x32, coordenadas BE32 e NBT little-endian completo. Apenas a conexão que acabou de colocar a placa pode enviar uma edição, até 1200 ticks, dentro do alcance e chunk transmitido. Cada linha aceita até 256 bytes UTF-8, sem controles. Aceitação encerra a autorização; quebra, troca de mundo e reconexão também a invalidam. Placas importadas não concedem autorização retroativa. |
| Caldeirão 380 → 118 | Níveis históricos 0..6; balde enche/esvazia água pura, garrafas adicionam/retiram dois níveis, poções normais e splash conservam tipo/variante. Mistura incompatível esvazia. Tinturas usam a paleta histórica e mistura RGB; couro recebe/lava cor consumindo um nível. Vazio limpa o conteúdo. Campos NBT desconhecidos da tile são preservados. Inventário cheio recusa a troca inteira. |

Inventário, terreno, conteúdo de tiles e entidades compartilham o journal existente. Criativo conserva ingredientes, mas editar a cor do próprio couro modifica suas propriedades. Recipientes sem capacidade e couro já na cor solicitada recusam o consumo. Caldeirão com poção/cor não produz balde de água pura. Não há conversão para flechas modernas ou pacotes posteriores ao protocolo 84.

## Persistência e eventos

**AESM0013** protege `MobState.cure_ticks` e o estado familiar de aldeões infectados, além do impulso de mobs por até oito ticks, incluindo suas combinações com documentos/NBT. Leitores mantêm formatos anteriores; cabeçalho antigo contendo cura/impulso ativos ou família infectada é recusado mesmo com CRC válido. Upgrade nativo conserva 13. O processo parado ou chunk descarregado pausa o contador. A ligação do anzol e a autorização do editor são temporárias; não sobrevivem ao reinício. A tração já aplicada conserva o movimento das entidades pela persistência existente.

`EntityInteractEvent` acrescenta `Cure` e `FishingPull` ao final dos discriminantes nativos existentes. `SignChangeEvent` permite veto/alteração das linhas por listeners nativos, com revalidação. No ABI WASM, o lote kind 8 acrescenta **26 Cauldron** e **27 SignEdit**, preservando 1..25; edição tem antes/depois do mesmo bloco. Consumo/desgaste também consulta o evento de inventário existente. Falha/trap é veto. Não há novo setter de terreno nem evento WASM dedicado ao texto ou ao vínculo do anzol.

## Validação

Testes Rust exercitam cancelamento, conservação, colisão varrida do anzol, PvP/identidade, edição/replay de placas, NBT truncado/duplicado/injeção de tiles, cura persistida e devolução de armadura. Testes de armazenamento verificam recusa de downgrade com CRC válido.

`scripts/legacy_interactions_smoke.py` percorre os quatro caminhos por UDP/RakNet 8, protocolo 84, num mundo temporário e verifica reinício. A cura inicia com a duração real; somente a etapa final da fixture é acelerada offline. Integra `scripts/check.sh`. Evidência da revisão: [legacy-interactions.json](../validation/legacy-interactions.json).

Os controles, animações, edição visual e cores no cliente original permanecem **NOT VERIFIED** até ensaio no aparelho. Essa limitação de homologação não representa ausência dos quatro caminhos no servidor.
