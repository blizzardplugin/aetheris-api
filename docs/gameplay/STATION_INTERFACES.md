# Interfaces de estações — protocolo 84

Atualização: as regras atuais de encantamentos, poderes e custos/desgaste da bigorna estão em [ENCHANTMENTS_AND_ANVIL.md](ENCHANTMENTS_AND_ANVIL.md). As evidências e limitações desta etapa anterior abaixo são históricas.


Esta revisão substitui o inventário compartilhado da bigorna e da mesa de encantamento por custódia privada do jogador. Implementação independente; os campos e o caso da janela 255 foram consultados em `AnvilInventory.php`, `TemporaryInventory.php`, `Player.php` e `Item.php` da referência fornecida, commit `65274c89ccbe3708e364b063b8c178c6a2ae452d`. O PHP não foi incorporado nem executado. Isso não certifica todos os gestos da interface do iPhone.

## Propriedade e fechamento

Cada jogador possui até uma estação temporária, com dois slots de encantamento ou duas entradas reais de bigorna. A terceira posição da bigorna é somente uma prévia calculada; ela não é um item no disco, não pode ser roubada por funil nem transferida como se já existisse. Baús, fornalhas, alquimia e automações continuam inventários persistentes do bloco.

Dois jogadores abrem o mesmo bloco com slots e ofertas independentes. As transferências ainda exigem conservação de ID, dano, encantamentos, nome e quantidade, estados anteriores válidos e veto de InventoryTransaction antes do commit. Encantar e confirmar bigorna usam Crafting=2 com o dono real no kind 6; não emitem uma falsa alteração de slots de bloco no WorldTransaction. Automações reais preservam kind 7/ator zero.

Fechar, sair do alcance, quebrar a estação, morrer, desconectar ou encerrar o servidor cancela propostas incompletas e tenta devolver integralmente os itens reais à mochila. Quando falta espaço, nada é descartado: a custódia persiste por UUID/domínio/mundo. Depois de liberar espaço e com a interface fechada, o tick tenta a recuperação. Enquanto houver itens pendentes, outra janela de bloco não abre. A devolução obrigatória de propriedade não pode ser vetada por plugin. Essa escolha evita perda por cota de entidades e difere do drop no chão da referência histórica. Na morte, itens cuja devolução falhou continuam na custódia; não são incorporados aos drops da mochila.

Snapshots AEIN e a custódia no AESM entram no mesmo redo journal. O ACK do pacote não promete fsync imediato: antes do journal durável, um crash pode reverter o lote inteiro. Recuperação de journal durável reaplica mochila/custódia juntas antes de aceitar login. O teste injeta uma interrupção entre essas duas escritas; não simula falha física do dispositivo.

## Bigorna

Depositar materiais não consome XP nem conclui reparo. O conteúdo completo mostra uma prévia derivada, sem enviar ContainerSetSlot de servidor para a bigorna: a referência histórica alerta para crash nesse caminho. A confirmação usa CraftingEvent 0x30, janela atual ou 255, apenas enquanto uma bigorna válida estiver aberta e ao alcance.

O servidor deriva reparo por material ou item, combinação de livros/encantamentos compatíveis e renomeação. Exige resultado completo exatamente igual ao calculado, nível suficiente e espaço para a saída. Vetos, resultado forjado, replay, janela incorreta, falta de nível ou mochila cheia não consomem XP nem entradas. Resultado confirmado vai uma única vez à mochila; ingredientes restantes continuam na custódia.

Nome: `display.Name` UTF-8, até **32 bytes**, sem caracteres de controle. Nome vazio remove a personalização. O custo de renomear é um nível adicional; um pedido sem nenhuma alteração é recusado. `RepairCost` i32 é histórico de trabalho retido na identidade; o servidor calcula o custo e valida o resultado. Survival exige custo menor que 40, com exceção da renomeação pura limitada a 39; criativo dispensa custo e desgaste. As regras completas de raridade, penalidade cumulativa e desgaste desta implementação substituem esse cálculo em [ENCHANTMENTS_AND_ANVIL.md](ENCHANTMENTS_AND_ANVIL.md).

NBT permanece tipado: `ench`, `display.Name` e `RepairCost` autoritativo. Campos desconhecidos, duplicados, UTF-8 inválido e tamanhos fora do limite são rejeitados. Lore, cor, Unbreakable, filtros e referências de livros/mapas estão implementados no [contrato atual](BOOKS_MAPS_AND_ITEM_PROPERTIES.md); NBT arbitrário continua recusado. O nome faz parte da identidade nas transferências, união de drops, armazenamento e eventos de plugin; não pode desaparecer durante uma transferência conservativa. Uma receita sem nome não consome silenciosamente um ingrediente personalizado.

## Atualização e dados anteriores

**Faça backup com o servidor parado antes de atualizar.** Não substitua configuração ativa, autenticação `legacy_local`, seed ou diretório do mundo por um exemplo.

Os formatos iniciais de nomes/custódia eram AEIN0004/AECT0003/AETX0004/AESM0002. Leitores atuais também aceitam os formatos posteriores de RepairCost, propriedades/documentos e estados combinados. A [tabela atual de formatos](../storage/FORMATS.md) documenta AEIN0006/AECT0005/AETX0006 e AESM0010; escrita é condicionada aos campos presentes. Rollback exige backup integral compatível.

Estações antigas podem conter itens persistidos por bloco, sem dono registrado. O primeiro jogador que abrir adota as entradas existentes para sua custódia, esvaziando o registro antigo no mesmo lote. Resultado de bigorna já produzido pela versão anterior é devolvido como item real; se não couber, a abertura é recusada e o bloco permanece intacto. Não há como reconstruir um dono que o formato anterior não registrava. Funis não inserem/retiram itens de estações temporárias.

## Cobertura e escopo restante

Testes Rust cobrem isolamento de dois jogadores, devolução/overflow, migração de resultado antigo, isolamento de funis, preview virtual, janela 255, confirmação única, vetos/forja/XP/espaço, nomes e restart. O cenário UDP `scripts/survival_systems_smoke.py` exercita ofertas, veto WASM com dono, reparo, renomeação com custo de cliente adulterado, transferência e restart. SDK real e parsers de disco/rede têm testes separados. O cliente sintético mantém retransmissão/ACK/NACK limitados: entrada simultânea pode atingir o limite por IP, que permanece habilitado no servidor. Resultados executados ficam em [station-interfaces.json](../validation/station-interfaces.json): 327 testes Rust, 5 parsers reais do SDK, 36 testes Python, Clippy/release e todas as suítes UDP PASS; imagem Docker da revisão `475e008` passou em três cenários com 512 MiB/2 CPUs. Isso não mede capacidade ou latência sob carga.

| Frente | Estado atual |
| --- | --- |
| Custódia, bigorna e mesa | Implementadas nos contratos de estações/encantamentos; evidência integrada em bfc267d |
| Demais recipientes e veículos | Funis, dispensers/droppers, alquimia, vagões e equipamento de equinos implementados em contratos próprios |
| Livros/mapas, pesca, criaturas e ecologia | Implementados conforme seus guias; não são recursos ausentes por causa das limitações desta entrega inicial |
| Agricultura, redstone/pistões e lava/fogo | Implementados com simulação limitada e persistência; não certificam todas as regras vanilla |
| Gestos/renderização das janelas no iPhone | NOT VERIFIED na revisão integrada |
| Cobertura integral de receitas, regras e IA | PARTIAL; ver [matriz consolidada](ITEMS.md) |
| Capacidade comercial desta revisão | NOT MEASURED |

A etapa ampla de **interfaces vanilla completas e todas as mecânicas documentadas permanece PARTIAL**. Esta entrega fecha contratos específicos de estações, não converte a lista acima em funcionalidades concluídas.
