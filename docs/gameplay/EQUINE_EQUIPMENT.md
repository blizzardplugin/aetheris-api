# Sela, armadura e inventário de equinos

> **Persistência atual:** [formatos e rollback](../storage/FORMATS.md). Números de schema específicos abaixo descrevem o primeiro formato necessário ao recurso; estados combinados podem exigir formatos posteriores, inclusive AESM0010.

Implementação para MCPE 0.15.10/protocolo 84, integrada ao commit `462b5e7`. A custódia,
transação e persistência têm testes automatizados; **a apresentação da janela,
flags de sela e gestos no iPhone original ainda são NOT VERIFIED**.

## Como usar o fluxo implementado

- Cavalo, burro ou mula adulto precisa estar domesticado. Só o dono UUID/domínio
  pode equipar ou abrir o inventário. `legacy_local` continua autodeclarado: o
  equipamento não autentica uma conta nem concede permissões administrativas.
- Sela 329 na mão + interação equipa uma sela. No cavalo, armadura 416/417/418/419
  na mão equipa/troca a armadura. O item anterior volta à mochila integralmente,
  ou a operação é recusada se não houver espaço. Em survival consome o item real.
- Em burro/mula, baú 54 na mão fixa um baú com quinze slots de carga. Um segundo
  baú não é consumido. O baú permanece preso até a morte, preservando seu nome.
  Cavalo não aceita baú; burro/mula não aceitam armadura de cavalo.
- Agachar e interagir abre a janela. Interagir com item não alimentar no próprio equino
  enquanto montado também solicita a janela; alimentos preservam cura/criação. Os caminhos usam Interact=1 já
  suportado e flags de agachamento; o gesto emitido pelo botão de inventário
  do aplicativo original precisa de captura. Não foi inventado um comando ou
  código moderno de interação para simular essa interface.
- Slot 0: sela; slot 1: armadura, somente cavalo. Sem baú são dois slots. Burro/
  mula com baú têm dezessete slots, dos quais 2..16 são a carga real.
- O dono pode retirar/trocar itens pela janela com transferências conservativas.
  Remover a sela durante montaria é recusado. Enquanto uma janela no chão está
  aberta, o animal pausa o deslocamento voluntário, mantendo gravidade/timers.
- Alcance, visão, vida, fase, interesse e proprietário são revalidados em cada
  proposta. Sair, desconectar, teleportar, mudar de mundo, perder alcance ou
  remover o equino fecha a sessão. Desmontar também fecha a janela e descarta propostas pendentes. Isso não devolve o conteúdo para a mochila:
  a custódia continua no animal. Existe um único editor por equino.

## Conservação e proteção

A janela usa o mesmo `PendingTransfer` limitado a dezesseis diferenças e um
segundo de prazo, com comparação do estado anterior antes do commit. Propostas
não balanceadas, itens forjados, slots ilegais, índices de outra janela e
alterações após fechar não concedem itens. A mesma disciplina vale em criativo
com a janela aberta: inventário de equino não é fonte irrestrita de catálogo.

Vetos nativo/WASM de InventoryAction::Transfer=4 recebem mochila/armadura/
Container nos índices reais antes de mudar a entidade ou o jogador. O enum
nativo AnimalInteraction recebeu Equipment/Chest para abertura/equipamento e
fixação de baú; falha de listener veta. Equipar diretamente usa também o veto
nativo de interação e InventoryAction::Animal=12 para consumo/devolução.
ABI binário de inventário e formatos do SDK não mudaram.

MobEquipment/MobArmorEquipment referentes ao próprio equino editado/montado são
apenas espelhos visuais: não concedem pilhas ou substituem transações. O servidor
reenvia o estado autoritativo. EID estranho não permite alterar outro inventário.

Armadura de cavalo reduz dano físico no servidor (pontos 3/5/7/11 para couro/
ferro/ouro/diamante), sem desgastar. Não substitui a armadura do jogador.
Pigmentação de couro/NBT arbitrário não faz parte do contrato tipado atual de
itens; nomes e encantamentos tipados existentes continuam preservados.

## Metadados e pacotes — evidência delimitada

| Campo implementado | Representação | Evidência / limite |
| --- | --- | --- |
| Porco selado | SetEntityData 0x22, índice 16 byte, valor 0/1 | Inferência do layout de espécies legado; visual original NOT VERIFIED |
| Equino domesticado/selado/com baú | SetEntityData, índice 16 Int BE32, bits 0x02/0x04/0x08 | Inferência histórica, não captura protocol84 |
| Armadura | MobArmorEquipment 0x1c, quatro pilhas, armadura na segunda | Codec84 confirmado; posição no cavalo inferida de fonte105 |
| Janela | ContainerOpen 0x2a, tipo12, contagem BE16, três Int BE32 zero e EID BE64 | Estrutura/EID confirmados84; tipo12/layout de slots ainda inferidos |
| Conteúdo | ContainerSetContent 0x2e, 2 ou 17 pilhas, zero links de hotbar | Estrutura84 confirmada; quantidade de carga inferida |
| Propostas | ContainerSetSlot 0x2c, janela/slot/hotbar_hint/pilha | Estrutura84 confirmada, autoridade derivada do estado do servidor |

Não se usam flags longas/varints, InventoryTransaction moderno, índices novos de
proprietário ou um pacote de inventário de cavalo de versões posteriores.
Os goldens verificam **o layout codificado escolhido** e rejeição de entradas
malformadas; não comprovam que o aplicativo original interpreta cada campo.

Referências factuais consultadas, sem copiar implementações:

- PocketMine do operador, commit `65274c89ccbe3708e364b063b8c178c6a2ae452d`:
  protocolo84, ContainerOpen com entityId, slots/armadura e itens416..419; não
  contém implementação de Horse que confirme os índices específicos.
- GenisysPro `f7a8137669fee83a9a2df79b6a309ef44fc58f1c`, 15/04/2017,
  **protocolo105/106**: Horse::setChestPlate utiliza a segunda pilha de armadura.
  Não foi tratado como prova direta de compatibilidade84.
- MiNET `b04b72da17a549fb67028a49686b6e089f21fffa`, 11/12/2017:
  Horse::GetMetadata conserva Int no índice16; não demonstra os bits no cliente84.
- BlockLauncher `64e5ef5959459b68496393c4794def25c856099f`, 21/08/2016:
  registra correção de fechamento de inventário de cavalo; confirma a existência
  dessa interface histórica, sem fornecer seus pacotes de rede.

A próxima aceitação original deve capturar abertura/conteúdo/propostas/fechamento
sem tokens/skin, confirmar tipo/slots/flags e observar sela/armaduras. Se houver
divergência, corrigir os campos em vez de declarar que o cliente foi homologado.

## Persistência, recuperação e drops

`MobState.equipment` mantém as pilhas reais de sela/armadura, baú e carga, com
validação de espécie/quantidade/metadata e catálogo. O bool de sela antigo é
materializado ao acessar o equipamento, sem criar uma segunda sela.
**AESM0007** reúne os estados de criaturas/equipamento e os estados de veículos,
redstone e física de `462b5e7`, impedindo perda silenciosa em downgrade.
AESM0001..6 das entregas anteriores continuam legíveis; um cabeçalho antigo com campos novos é recusado mesmo após
recalcular o CRC. Nomes dos itens, inclusive baú, sobrevivem ao restart/drop.

A custódia vai ao mesmo DurableBatch/journal do inventário. Interrupção após
salvar apenas a mochila é recuperada com o equipamento correspondente; replay
é idempotente. Morte gera as pilhas de equipamento/carga e o baú. Sem capacidade
para todos os drops, a remoção é adiada conservando a entidade, sem emissão
parcial. O próximo commit possível produz uma única cópia de cada item.
Rollback do binário exige backup integral compatível, com servidor parado;
não apague somente simulation.aesm. Nenhum volume ou TOML do operador é trocado.

## Verificação

Testes Rust cobrem custódia, slots, troca, dono, vida/alcance, proposals pendentes,
fechamento, mirrors forjados, armadura física, carga, nomes, quotas, restart,
recuperação parcial de journal e recusa de downgrade. O cenário independente
`scripts/equine_equipment_smoke.py` usa UDP/RakNet8, assinatura real, janela,
consumo/transações survival, carga, restart e veto WASM. A domesticação é
preparada explicitamente **somente na fixture temporária parada**: esse cenário
não anuncia teste de domesticação nem cliente original.

Resultados desta fonte: `docs/validation/equine-equipment.json`. Windows,
Docker desta revisão, pigmentação de couro e desempenho específico de mobs
não recebem alegação de teste sem evidência adicional.
