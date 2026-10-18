# Montaria, navegação e ataques — MCPE 0.15.10

## Situação atual — b525c0a

Domesticação/criação/tosa, montaria/equipamento, navegação/ataques e a continuação de enderman/aldeias/portas/explosões estão implementadas nos respectivos contratos. [Ecologia atual](ECOLOGY.md), [equipamento de equinos](EQUINE_EQUIPMENT.md), [matriz de mecânicas](ITEMS.md) e [formatos atuais](../storage/FORMATS.md) prevalecem sobre as ausências da primeira entrega abaixo.

AESM0010 protege os estados de ecologia e suas combinações; Anvil=21/ItemFrame=22 permanecem, EndermanPickup/EndermanPlace/MobDoor usam 23/24/25. UI/metadados/gestos e equivalência integral de IA no iPhone continuam sem homologação. Cura de zumbi-aldeão está implementada no [contrato de interações](LEGACY_INTERACTIONS.md). Saúde/absorção decimais, predação/fuga, comportamento à distância, repouso de morcegos, drops e física foram ampliados no [contrato de precisão](SPECIES_BLOCKS_COMBAT_PRECISION.md). AESM0015 protege os campos novos; comércio/bosses posteriores continuam fora do alvo nativo escolhido.

O [estado atual consolidado](../STATUS_ATUAL.md) e o [relatório de validação](../validation/gameplay-completion.json) identificam o que foi executado nesta revisão.

## Registro histórico da primeira entrega

As descrições de ausência, schemas e resultados nesta seção pertencem à etapa original; não são o roteiro atual. Consulte os contratos vinculados acima para as ampliações publicadas.

**Continuação da etapa histórica:** [Equipamento e interfaces](EQUINE_EQUIPMENT.md) implementa os campos/janelas antes pendentes e a custódia AESM0007. Os índices/tipo ainda são inferências históricas explicitadas; homologação no iPhone continua NOT VERIFIED. O texto abaixo registra a revisão anterior de montaria.


Implementação local complementar a [MOBS.md](MOBS.md), sem publicação. O código
continua direcionado ao protocolo 84. **A integração com os controles e visuais
do iPhone original desta revisão ainda é NOT VERIFIED**; testes sintéticos não
substituem essa aceitação. Não se declara paridade integral com a IA vanilla.

## Montaria autoritativa

- Cavalo, burro e mula adultos aceitam montaria com mão vazia. Um equino selvagem
  inicia tentativa de domesticação após 40 ticks montado. A chance usa temperamento
  persistente 0..100 e contador persistente; falhar aumenta temperamento em cinco
  e desmonta. Veto nativo impede a tentativa sem alterar dono/temperamento.
- Equinos domesticados aceitam sela 329; survival consome uma unidade somente
  depois dos vetos. Só o dono UUID/domínio pode equipar ou montar. Sem sela o
  equino pode ser montado, mas não recebe controle de direção/salto.
- Porco adulto aceita sela e um passageiro. Direção exige vara com cenoura 398
  selecionada. Porcos não são tratados como companhias domesticadas.
- Uma conexão ocupa no máximo um animal; um animal aceita um passageiro.
  Ocupação, controles, borda do botão de salto e cache de caminhos são temporários.
  Desconexão, morte, teleporte, mudança de mundo, perda de interesse e remoção
  do animal liberam a ligação. Reconectar/reiniciar não restaura passageiro.
- O host normaliza os controles, calcula o movimento no tick e revalida a colisão
  do animal **e** do passageiro. Não concede coordenadas do MovePlayer/MoveEntity.
  Limites atuais: equino 0,22 bloco/tick; porco 0,12; impulso de salto 0,48,
  somente no chão e com equino controlável. Sem controles por dez ticks, para.
  Esses valores são parâmetros do simulador, não medições de fidelidade vanilla.
- MoveEntity do próprio veículo pode informar intenção limitada/rotação. Pedidos
  de outro jogador, EID diferente ou deslocamento maior que um bloco são recusados.
  Não se exige que um cliente de montaria confie em teleporte para movimentar.
- Veto nativo/WASM de movimento desfaz o passo de ambos. Saída voluntária não é
  cancelável: não se permite que um plugin prenda um jogador na montaria. A busca
  de saída verifica até doze posições laterais com chão; sem saída segura mantém
  a posição livre do passageiro, desfazendo a ligação mesmo assim.
- Sela acompanha o journal com inventário/entidade. A morte gera uma sela física
  sob a mesma cota de drops; adiamento por cota não duplica o equipamento.

`SetEntityLink` 0x24 usa dois BE64 e tipo 0/1; o jogador recebe EID local zero.
A ligação é repetida para observadores que passam a enxergar o animal. A flag
histórica RIDING (bit 2 de DATA_FLAGS) acompanha entrada/saída. Não foram
inventados campos de sela/armadura de cavalo: o layout desses metadados específicos
não está demonstrado nas referências consultadas. A janela de equipamento de
cavalo, aparência da sela e o gesto original de montar exigem validação adicional.

## Navegação residente

A* calcula um caminho local de até 128 expansões, com **2.048 expansões por mundo
por tick**, cache de dez ticks e no máximo uma entrada por entidade (teto 1.024).
A busca visita vizinhos cardinais, permite subir um bloco e descer até dois,
rejeita lava/fogo/cactos/água para terrestres, chão ausente e chunks não residentes.
O próximo nó é revalidado: um bloco colocado depois da busca invalida o cache.
O movimento ainda passa pelo integrador com subpassos de colisão; caminho não
concede teleporte nem atravessa parede. Ao esgotar orçamento, espera/reutiliza
caminho válido; a busca não cria tarefas ou filas ilimitadas.

Companhias e animais atraídos por alimento podem contornar obstáculos em vez de
exigir visão direta para cada passo. Visibilidade continua obrigatória para
interagir, atingir ou iniciar um ataque. Aranhas tentam escalar quando a direção
está obstruída e há espaço vertical; slimes/magma cubes alternam espera e saltos.
Lulas procuram células conectadas de água. Voo usa até 18 direções/correções
verticais, com quatro amostras de volume por candidato, sem carregar vizinhos.
Não há busca global entre mundos, abertura/quebra de portas ou garantia de
achar uma passagem fora do horizonte/orçamento. Regiões muito grandes podem
exigir recalcular caminhos ao longo de vários ticks. CPU/RSS sob carga: **NOT
MEASURED**, sem promessa de TPS ou otimização medida nesta revisão.

## Ataques por espécie

- **Ghast:** visão/alcance válido, carga de vinte ticks, bola de fogo 85, intervalo
  de quarenta ticks. Projétil percorre segmentos; impacto produz explosão limitada
  e cancelável, com dano e bloco decididos separadamente. Ataque corpo a corpo
  do jogador pode rebater a bola com custo de ferramenta/vetos e direção validada;
  bola devolvida pode matar ghast. Rebatida preserva a política PvP e a identidade
  do lançador, inclusive depois de persistir o projétil.
- **Blaze:** carga de sessenta ticks, três bolas 94 com seis ticks entre elas,
  descanso de cem ticks; em curta distância usa melee com cooldown. Impacto
  causa dano e só aplica fogo após dano autorizado. Criaturas do Nether imunes
  não recebem fogo. Não cria fogo permanente em blocos: propagação/extinção de
  incêndios de terreno não faz parte deste subsistema.
- **Bruxa:** sem melee artificial. Escolhe lentidão, veneno, fraqueza ou dano
  conforme distância/efeitos/vida do alvo. Antes de atacar pode beber resistência
  ao fogo, respiração aquática, cura ou velocidade, durante 32 ticks. A decisão
  e o consumo inacabado sobrevivem ao journal; cura não excede vida máxima.
- **Esqueleto/stray e poções:** mira resolve a trajetória discreta de arrasto e
  gravidade do próprio simulador em até oitenta tentativas de tempo de voo.
  Não depende de hits declarados pelo cliente. Stray só aplica lentidão depois
  de dano confirmado; sem trajetória viável, aguarda e se aproxima.
- **Enderman:** olhar realmente alinhado de jogador survival visível provoca
  agressão, exceto com abóbora equipada. Água/chuva e colisão de projétil tentam
  até seis destinos secos, livres, com chão residente. Sem destino seguro não
  inventa chunk nem ignora colisão. Carregar/recolocar blocos não existia nesta primeira etapa e foi implementado na [ecologia atual](ECOLOGY.md).
- **Golems/lobos e demais melee:** preservam os vetos de dano, cooldown,
  propriedade e defesa já documentados. Não há reputação/aldeia ou equipamento
  completo de mobs nesta alteração.

Bolas de fogo vivem até 200 ticks carregados. **Todos os lançadores compartilham
64 projéteis**, além do teto global. Falta de capacidade adia o ataque; nunca
permite crescimento ilimitado. Os timers só avançam em chunks residentes.
Explosões conservam a lista pequena de blocos frágeis e ausência de drops do
terreno descrita em MOBS.md: usava resistência simplificada naquela etapa; o motor unificado atual está em [ECOLOGY.md](ECOLOGY.md).

## Persistência e compatibilidade de código

AESM0005 identifica sela, temperamento, ciclos de ataque e bolas de fogo.
AESM0001..4 continuam legíveis. Regravar o cabeçalho antigo, mesmo com CRC
recalculado, é recusado. Um rollback exige restaurar o backup integral anterior;
não apague somente simulation.aesm. Nenhum TOML/volume do operador é substituído.

O enum nativo `AnimalInteraction` recebeu `Saddle`/`Mount`; extensões Rust com
matches exaustivos precisam ser ajustadas. Diferenças reais de inventário usam
WASM InventoryAction::Animal=12; movimento usa o contrato Move existente. Não
há um novo hook WASM dedicado a toda decisão de IA. Explosão de ghast reutiliza
BlockUpdateCause::MobExplosion=20. Não muda o layout de payload dos SDKs.

## Referências e aceitação

Fatos de protocolo consultados; nenhum código PHP/Java/C# copiado:

- PocketMine fornecido pelo operador, commit
  `65274c89ccbe3708e364b063b8c178c6a2ae452d`: Info84, MoveEntity, PlayerInput,
  Interact, SetEntityLink e bit RIDING. O helper Entity::setLinked usa valores
  divergentes das constantes do pacote; esta implementação segue TYPE_RIDE=1 e
  TYPE_REMOVE=0. A escolha **precisa de captura no cliente original**.
- Nukkit `8a786e61539ed090392f20159868090003cf8c65`: ProtocolInfo84 e constantes
  REMOVE=0/RIDE=1/PASSENGER=2; nomes dos dois EIDs diferem da referência PHP.
- MiNET `a7adee03574d4b76d926d6d8da09eac8d8e6f9fc` (06/08/2016): RiderJump0x11
  vazio, MoveEntity0x0f e EntityType85/94. Isso fixa a referência histórica; a
  existência do ID não prova que a apresentação no iOS já foi testada.

`scripts/mobility_smoke.py` usa UDP/RakNet8 real e login assinado: sela em
survival, ligação, controles, recusa de teleporte forjado, parada sem controle,
saída, desconexão/reconexão, persistência/restart e veto WASM de movimento montado. Também exige zero rate limits
na cota padrão. Testes Rust exercitam ocupação, veto, colisão, navegação,
trajetórias, limites, dano/fogo, rajadas, persistência e rejeição de downgrade.
Resultados desta fonte devem ser consultados em `docs/validation/mobility.json`.

Para aceitação original: montar/desmontar cavalo/burro/mula e porco, saltar,
contornar paredes, trocar de mundo e reconectar no iPhone; observar carga,
rajadas e rebatida. Registrar captura sem tokens, versão exata e resultado antes
de declarar compatibilidade completa dessa interface.
