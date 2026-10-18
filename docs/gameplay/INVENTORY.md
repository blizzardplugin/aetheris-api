# Inventário persistente e crafting

AETHERIS ENTERPRISE — Engenharia brasileira. Desempenho sem fronteiras.

## Identidade e armazenamento

O inventário é associado ao UUID e ao domínio de confiança dentro de cada mundo. WorldTP carrega o perfil do destino. A viagem por portal usa custódia durável para transportar o perfil e seus recursos entre mundos; veja [DIMENSIONS_AND_PORTALS.md](DIMENSIONS_AND_PORTALS.md). Trocar o nome não troca o inventário; trocar UUID, domínio ou mundo usa outro registro. Em `legacy_local` e `self_signed`, UUID/nome são autodeclarados: persistência não autentica contas e não impede alguém de apresentar a identidade local de outra pessoa. O domínio trusted é separado do domínio local, mas também requer confiar nas autoridades configuradas. Tokens, chaves de sessão, nomes e skins não são gravados nos snapshots.

`players/<domínio+uuid hexadecimal>.aein` guarda a chave binária de 17 bytes, 36 slots, quatro peças de armadura, nove ligações de hotbar, seleção e CRC32. AEIN0001 é o formato inicial de 239 bytes; os formatos atuais aceitos vão até AEIN0009, escolhidos conforme vitais, encantamentos, nome, RepairCost e propriedades tipadas. CRC detecta corrupção acidental, não adulteração por quem já pode escrever no diretório. Não editar enquanto o servidor está executando. O formato inicial não tinha tags; os formatos estendidos preservam as propriedades tipadas do contrato atual, NBT adicional inline de até 512 bytes e referências documentais para NBT maior, dentro dos limites do contrato de migração. Saúde decimal usa AEIN0009; AEIN0008 protege referências externas. [Formatos e rollback](../storage/FORMATS.md).

A leitura antecede StartGame/inventário inicial. Arquivo ausente recebe o inventário inicial; truncamento, checksum, schema, links repetidos/fora dos limites, catálogo ou armadura incompatível negam aquele login e preservam o arquivo. Não há regeneração silenciosa de inventário corrompido. O operador deve restaurar backup com o servidor parado.

Na versão atual, checkpoints verificam todos os participantes antes de capturar cada lote, além do disconnect/shutdown e das mutações explícitas. Existe no máximo um commit em andamento; snapshots mais novos permanecem pendentes até seu próprio ACK. A fila, revisões e snapshots são finitos: admissão é limitada quando as pendências atingem o orçamento de sessões. Reconexão aguarda a confirmação do snapshot anterior. Um ACK de revisão antiga não remove uma revisão nova. O worker escritor existente executa toda leitura, escrita, fsync e substituição; nada disso ocorre no tick. Falha de escrita encerra o serviço com erro explícito. Shutdown aguarda até dez segundos e informa gravações incompletas.

A substituição atômica usa arquivo temporário, fsync, rename e fsync do diretório no Unix. Crash antes da confirmação pode perder alterações desde o último checkpoint; não há promessa de perda zero. Jogador, chunk e block entities agora participam de um redo journal conjunto; recuperação precede qualquer leitura de mundo/login. O rollback de mudanças ainda não duráveis afeta o lote inteiro, sem prometer perda zero ou durabilidade por ACK RakNet. Ver [SURVIVAL_CONTAINERS.md](SURVIVAL_CONTAINERS.md). Windows nativo ainda precisa de ensaios de durabilidade; Docker Desktop utiliza o caminho Linux testado.

## Crafting implementado

Livro com **469 receitas de crafting e 27 de fornalha**, incluindo as 313 definições shaped/shapeless normalizadas da referência histórica. UUIDs das 161 receitas publicadas preservados. Variantes de materiais, alimentos, corantes, mecanismos, transporte e reparos estão cobertos. Contrato, tabela de XP, proveniência e limites em [CRAFTING_AND_SMELTING.md](CRAFTING_AND_SMELTING.md).

Receitas shaped e shapeless têm UUIDs próprios, são anunciadas no login e aceitam uma operação por evento. O servidor confere UUID, tipo, grade/ingredientes, resultado, quantidade, materiais existentes e capacidade final. Grades shaped compactas, de quatro e nove slots aceitam translação e espelhamento; a forma compacta também é aceita. Ingredientes têm quantidade unitária por célula. A transação opera numa cópia de 36 slots e só confirma após inserir todos os resultados e recipientes devolvidos. Sem material, sem bancada exigida, resultado adulterado ou inventário cheio: nenhum item é consumido ou criado e o cliente recebe correção.

Receitas maiores que 2×2 ou shapeless com mais de quatro ingredientes exigem interagir com uma bancada carregada, a até sete blocos; cada crafting revalida distância e presença do bloco. Fechar a interface revoga esse contexto. Receitas comuns usam a janela principal 0; confirmações de bigorna têm um fluxo próprio em [ENCHANTMENTS_AND_ANVIL.md](ENCHANTMENTS_AND_ANVIL.md). Não há fallback por resultado para UUID desconhecida.

O padrão continua **criativo**. Propostas do catálogo podem criar/remover pilhas nesse modo quando não há recipiente aberto; survival e janelas de recipiente usam conservação. Crafting continua consumindo ingredientes definidos e validando resultado. Baús/fornalhas, funis e entidades de item possuem fluxos conservativos; crafting desktop flutuante não é introduzido.

## Protocolo e aceitação

Protocolos de aplicação 84: CraftingData `0x2f`, contagem BE32, entradas com tipo BE32/tamanho BE32, corpo shaped/shapeless, até quatro resultados e UUID binária; tipos 2/3 para fornalha; flag final de limpeza. CraftingEvent `0x30`: janela u8, tipo BE32, UUID16, contagens BE32 e slots com NBT tipado limitado. ContainerClose `0x2b`: janela u8. Nenhum varint moderno.

O padrão continua **criativo**. Propostas do catálogo podem criar/remover pilhas nesse modo quando não há recipiente aberto; survival e janelas de recipiente usam conservação. Crafting continua consumindo ingredientes definidos e validando resultado. Baús/fornalhas, funis, entidades de item e máquinas possuem contratos próprios de transferência/coleta, integrados ao journal. O alvo continua sendo a interface histórica MCPE, não o crafting de versões desktop posteriores.

Fatos de campos consultados no snapshot histórico `65274c89ccbe3708e364b063b8c178c6a2ae452d` dos arquivos de protocolo e BinaryStream/UUID; implementação Rust escrita independentemente e fatos numéricos das receitas normalizados com proveniência. Não foi incorporado o código de transações do fork, que inclusive contém um bypass de validação de crafting. O decoder limita nove entradas e quatro resultados antes de alocar e exige consumo completo.

As receitas shaped usam grade row-major explícita. O writer PHP fornecido contém índices peculiares em formas não quadradas; a referência isolada não comprova o comportamento do cliente. Validação de grade, tipo, janela e UI no iPhone original permanece **NOT VERIFIED**; o teste sintético não deve ser apresentado como aceitação do cliente. O operador adiou esse ensaio para a rodada integrada.

Testes: `cargo test -p aetheris-storage -p aetheris-game -p aetheris-protocol` e `python3 scripts/inventory_crafting_smoke.py` após compilar release. O cliente de teste usa serialização Python independente para auditar o livro, crafting válido/inválido, consumo, reconexão, armadura/hotbar e reinício, além de corrupção preservada.

## Integração com plugins

`GameEvents.inventory` despacha InventoryTransactionEvent nativo; WASM assina kind 6. Catálogo/receita/materiais/espaço são verificados antes do evento. O payload contém origem e até 16 diferenças imutáveis (área/slot/antes/depois). Cancelamento ou erro impede o commit inteiro, inclusive fonte/balde na coleta de água. O SDK Rust decodifica o lote sem heap. Slots idênticos, espelhos e seleção não emitem esse evento. Comandos `give`/`clear` usam a origem administrativa 4; todos os lotes de até 16 diferenças são autorizados antes de confirmar o conjunto completo.

O plugin opcional `plugins/sdk-example` demonstra políticas sobre diamantes, capacete, tábuas por crafting e coleta; não é carregado por padrão. `scripts/inventory_events_smoke.py` executa o guest Rust compilado no servidor UDP, verifica rollback/persistência e injeta trap em outro módulo. O módulo que falha é removido; futuras ações não mantêm proteção implícita. Contrato binário completo em [ABI_V1.md](../plugin-api/ABI_V1.md). Journal conjunto e transferências conservativas de recipientes/survival foram adicionados; survival completo continua pendente.

## Ampliação de schema

A escrita atual escolhe AEIN0001..0009 conforme os campos; criativo também pode exigir formatos estendidos para itens/propriedades. Saúde decimal usa AEIN0009 e AETX0009; consulte [o contrato de precisão](SPECIES_BLOCKS_COMBAT_PRECISION.md).

**Origem histórica dos vitais:** survival introduziu `AEIN0002`, com 245 bytes: os mesmos campos de v1, seis bytes de saúde/fome/saturação/exaustão antes do CRC. Leitura v1 permanece suportada e recebe necessidades iniciais padrão na migração; criativo sem campos estendidos pode manter v1; alterar administrativamente para criativo reinicia necessidades, preservando os itens. Danos de ferramentas/armaduras são limitados pela durabilidade nominal, sem confundir damage com variantes do catálogo criativo. Nenhum save corrompido é substituído por um kit novo.

## Administração e mundos integrados

Administrative=11 foi acrescentado sem reutilizar Transfer=4. Perfis, necessidades e efeitos são persistidos no diretório de cada mundo. WorldTP recarrega o perfil do destino; não compartilha inventário entre mundos. A política mantém cada mutação sob o journal correspondente. Backup v3 inclui contêineres e estado dinâmico. Consulte docs/plugin-api/BUILTINS.md para barreiras e limites.

Perfis PHP históricos por nome são importados offline com `--players` e `--identities`; o nome não autentica uma UUID. Slots TrueSlot/armadura, XP e dados adicionais seguem [MIGRATION.md](../world/MIGRATION.md).
