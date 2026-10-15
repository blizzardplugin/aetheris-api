# Inventário criativo e sincronização MCPE 84

O operador forneceu os seguintes metadados do iPhone informado como 0.15.10: Login 7258 bytes, MovePlayer 35, oito ContainerSetSlot (0x2c) de 8 bytes, MobEquipment (0x1b) de 13 bytes e MobArmorEquipment (0x1c) de 17 bytes. O Aetheris ainda não decodificava 0x2c/0x1c e encerrava a sessão. Esses tamanhos correspondem a slots air, equipamento air e quatro peças de armadura air nos layouts da referência; valores de janela/índices/EID não estavam presentes nessa primeira captura sanitizada.

## Contrato implementado

- ContainerSetSlot: ID, janela u8, índice BE16, hint de hotbar BE16, ItemStack legado. Item air tem somente BE16 zero; NBT não vazio, trailing bytes e truncamentos são recusados. Na janela principal o hint não muda o mapeamento. Na janela especial 0x7a (122), ele identifica o vínculo da hotbar espelhado pelo cliente; essa mensagem confirma estado existente e não altera o mapeamento. Mudanças autoritativas continuam passando por MobEquipment.
- MobArmorEquipment: ID, EID BE64 e exatamente quatro ItemStack. EID local deve ser zero. Sincronização air é aceita; propostas de armadura não vazia recebem correção para o estado vazio. Armadura e combate não foram implementados.
- Inventário real contém 36 slots. ContainerSetContent inicial transmite 45 slots (36 reais + 9 auxiliares air) e nove entradas de hotbar: índice real +9, ou -1 para seleção vazia. O baseline enviava somente 36 slots e índices 0..8.
- MobEquipment do cliente tem mapeamento 9..44 para slots reais 0..35; 255 significa vazio. Selecionar índice duplicado troca os dois links da hotbar. O item informado deve corresponder ao slot autoritativo; divergência gera ressincronização sem conceder item. EID/índice inválidos continuam rejeitados.
- Após spawn, propostas em janela 0 e slots 0..35 só podem adicionar/remover itens do catálogo criativo de nove blocos, com data zero e quantidade 1..64, ou air. Antes do spawn não há mutação. Propostas fora do catálogo recebem correção do slot atual; janelas/índices inválidos não abrem inventários nem concedem acesso. Janela de armadura 0x78 aceita somente o estado vazio nos quatro índices válidos.
- Alterar um item segurado atualiza a visualização dos outros jogadores. PlaceBlock consulta o item da hotbar autoritativa, incluindo remapeamento e seleção vazia. Nenhum desses pacotes concede modo de jogo, permissões ou mutações livres de mundo.

## Referências e independência

Layouts e comportamento estudados na distribuição histórica já identificada em MCPE_0_15_10.md: ContainerSetSlotPacket.php, MobArmorEquipmentPacket.php, PlayerInventory::sendContents/setHeldItemIndex e tratamento de ambos os IDs em Player.php. A declaração dos campos e as regras de índice foram implementadas independentemente em Rust; não há execução nem cópia do código PHP.

## Validação e limites

Fixtures de bytes independentes verificam tamanhos 8/17, consumo completo, NBT recusado, padding/mapeamento +9 e hotbar vazia. Testes autoritativos cobrem a sequência de limpeza inicial, item fora do catálogo, quantidade/metadata proibidas, remapeamento/troca de links, janela/índice inválidos, estado pré-spawn e EID estrangeiro. O smoke UDP usa RakNet 8 e reproduz os IDs/tamanhos capturados com índices reconstruídos, verifica correção de item inválido e depois continua chat/comando/movimento/blocos/persistência. Isso não equivale à captura binária original.

Inventário continua criativo e limitado; crafting, sobrevivência, armadura, baús, transações atômicas de múltiplos slots, persistência de jogador e InventoryTransactionEvent não foram implementados. A nova imagem ainda exige teste no iPhone e observação visual do mundo. `client_compatibility_verified` permanece falso.

Resultado consolidado em [inventory-sync.json](../validation/inventory-sync.json): 138 testes Rust, 26 testes Python, build/release/Clippy, smokes nativos e Docker default/Pterodactyl PASS. Essa evidência não aprova o cliente original.

## Reteste: janela 122 observada

A captura seguinte identificou sete propostas não vazias (13 bytes) na janela 0, slots 1/2/4/5/6/7/8, e oito espelhos na janela 122, índices 10..17 com hints 1..8. O handler anterior aceitava somente janelas 0 e 0x78, portanto a janela 122 entrava na rejeição de pacote inválido.

A janela 0x7a agora é reconhecida como sincronização em leitura: índice wire 9..44 corresponde a índice real 0..35; hint deve apontar para um dos nove vínculos já existentes e o ItemStack deve corresponder ao servidor. O sentinela BE16 65535 confirma um vínculo já vazio. Um espelho válido é idempotente e não produz resposta para evitar ciclos de eco. Índices/hints inválidos, itens divergentes ou tentativa de mudar vínculo são rejeitados com métricas e ressincronização autoritativa; nenhum item/link é criado por essa janela e não há desconexão apenas por essa diferença. As cotas de input/output continuam em vigor.

A referência histórica declara SPECIAL_HOTBAR=0x7a, mas seu handler não implementa essa janela explicitamente. O reconhecimento dos campos/hints foi motivado pelos metadados do cliente real, não por cópia do PHP. Os itens exatos da captura não foram fornecidos: fixtures usam o catálogo do servidor. Três testes Rust novos cobrem layout de 13 bytes, repetição idempotente, seleção vazia, injeção de item, tentativa de remapear e índices fora dos limites. O smoke UDP/Docker compartilhado reproduz a sequência e confirma que os espelhos válidos não provocam ressincronização.
