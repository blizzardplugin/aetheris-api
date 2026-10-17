# Enderman, aldeias, portas e explosões — MCPE 0.15.10

Implementação iniciada sobre `7716cef` e publicada com a conciliação `bfc267d`. O contrato abaixo descreve a implementação desta revisão, substituindo as limitações correspondentes nos documentos históricos MOBS/MOBILITY_AND_COMBAT. Recursos de versões posteriores, como comércio com janela e aldeias por camas/estações de trabalho, não foram adicionados.

## Enderman: custódia física

O enderman adulto transporta uma única combinação de ID/metadata. A lista permitida inclui grama, terra, areia normal/vermelha, cascalho, flores, cogumelos, cacto, abóbora, melancia e micélio. Contêineres, TNT, bedrock e blocos fora dessa lista são recusados. Há uma tentativa aleatória limitada a cada 20 ticks carregados: chance 1/10 para pegar e 1/100 para recolocar, em uma vizinhança de até quatro blocos. A linha de visão não atravessa paredes nem carrega chunks.

Pegar transfere o bloco para `MobState.carried` somente após aprovar o lote. Recolocar exige ar, apoio residente sólido e ausência de colisão prospectiva com ocupantes. Veto conserva terreno e custódia. Morrer produz exatamente uma pilha do bloco carregado, além do loot normal; falta de espaço adia a morte pelo mecanismo existente. Journal recupera bloco e entidade juntos.

A rede envia metadata legada 16/short BE e 17/byte, com limpeza ao recolocar e reenvio para novos observadores. **O tipo/índice específico de enderman é uma inferência histórica, não demonstrada pelo Enderman incompleto das referências PHP consultadas.** O codec e o trânsito UDP são testados; aparência e aceitação desse campo no iPhone original continuam NOT VERIFIED.

## Aldeias e famílias

Uma casa precisa de uma porta de madeira completa, apoio e espaço interno, com diferença de exposição ao céu entre os cinco blocos de cada lado. O índice residente tem cursor independente do redstone: até 64 componentes visitados a cada 20 ticks e até 1.024 casas. Casas removidas, modificadas ou descarregadas deixam o índice; a referência persistente do aldeão é revalidada ao retomar. A descoberta não gera construções nem lê discos no tick.

Aldeões procuram casas próximas; à noite e durante chuva buscam abrigo, durante o dia circulam/socializam e retornam quando se afastam. Fogem de zumbis próximos. O agrupamento usa raio de 32 blocos em torno da porta de referência; não é uma reprodução exata do agrupamento do executável proprietário.

Adultos coletam pilhas físicas de pão, cenoura, batata, beterraba e trigo; coleta tem veto nativo `EntityItemPickupEvent` sem jogador fictício. Pão vale quatro unidades; os vegetais valem uma. Três trigos produzem quatro unidades de alimento, equivalentes a um pão. Custódia máxima: 24 unidades e 12 trigos. Há partilha conservativa de seis unidades entre adultos próximos. Na profissão básica de agricultor atualmente representada, lavouras maduras adjacentes são colhidas/replantadas após o veto de blocos: trigo, cenoura, batata e beterraba, respeitando metadata de maturidade. Não há catálogo de rotinas profissionais/comércio de versões posteriores.

Reprodução exige dois adultos próximos com 12 unidades cada, capacidade disponível (`floor(portas * 0,35)`) e cortejo de 300 ticks de trabalho. Ambos pagam alimento após o veto nativo `EntityBreedEvent`. O filhote cresce por 24.000 ticks carregados; pais têm intervalo de 6.000 ticks. Recursos esgotados ou veto não criam filho nem consomem alimento. Idade, alimento, cortejo, casa e reputação sobrevivem ao restart; janelas modernas não são usadas.

Agressões reais registram reputação por UUID/domínio, com até 16 identidades por aldeão e valores -30..10. Golems próximos respondem à agressão; reputação de -15 ou menos reativa defesa. Uma aldeia com pelo menos 21 casas e dez moradores pode criar um defensor por dez moradores, se `mob_spawning` estiver habilitado e houver espaço/chão residente. Zumbis perseguem aldeões, atacam após verificar linha de visão e podem infectá-los após dano fatal aprovado (normal: 50%; difícil: 100%; fácil: sem conversão). Curar zumbi-aldeão não faz parte deste contrato.

Há orçamento agregado de 128 unidades de trabalho ecológico por mundo/tick e rotação depois de esgotamento. Sob carga, decisões de alimentação/cortejo/descoberta podem atrasar; idade/cooldowns continuam em ticks residentes. Não há promessa de 20 TPS para qualquer população.

## Portas na navegação

O A* existente mantém 2.048 expansões por mundo/tick. Ele pode planejar travessias de portas de madeira para aldeões e, na dificuldade difícil, zumbis/zumbis-aldeões/husks. Parede, teto e portas de ferro continuam obstáculos; planejar não autoriza atravessar a colisão real.

Aldeão abre a metade inferior com veto de bloco e agenda fechamento após 60 ticks carregados. Fechar revalida ambas as metades, alteração manual, energia redstone e colisão com ocupantes; veto/ocupante adiam por 20 ticks. A fila persistente contém até 256 portas e congela em chunks ausentes. Remover o aldeão não perde a obrigação de fechamento.

Zumbi trabalha durante 240 ticks sobre a mesma porta, apenas na dificuldade difícil. Alterar porta/objetivo invalida o trabalho. Veto preserva a porta e progresso; sucesso remove as duas metades atomicamente, sem fabricar um drop de jogador. Progresso é persistido; ferro não é convertido em madeira nem destruído por essa rotina.

## Explosões unificadas

TNT continua com força quatro, creeper usa três e a bola grande de ghast usa um. O mesmo motor traça 1.352 raios com resistência, calcula exposição na geometria **antes** da destruição e aplica dano/recuo. Inclui blocos resistentes, absorção por fluidos, portas inteiras, drops, conteúdo real de contêineres, TNT encadeada, veículos e itens físicos. PvP/identidade do projétil rebatido continuam revalidados; rebatida contra ghast conserva o dano especial.

`ExplosionEvent`/WASM kind 12 vetam a explosão inteira. Todos os lotes de inventário e terreno são autorizados antes da primeira mutação. Dano por alvo conserva seu veto próprio. O veto de terreno agora impede também o dano daquela explosão; isso substitui a separação do simulador simplificado anterior. Cota agregada existente: quatro explosões por mundo/tick; até 4.096 registros, sem truncamento. Borda ausente/cota/veto não consomem creeper: ele permanece com fusível 29. Bola de ghast espera sem avançar até resolver ou expirar sua vida limitada.

A bola de ghast pode iniciar até nove células de fogo numa decisão separada com causa Fire; o fogo continua cancelável e usa a simulação já existente. A bola pequena de blaze preserva impacto/ignição próprios. Explode 0x15 usa força explícita e somente registros de chunks enviados ao observador.

## API, persistência e validação

Causas aditivas no kind 8: MobExplosion=20 preservada, Anvil=21 e ItemFrame=22 preservadas; EndermanPickup=23, EndermanPlace=24 e MobDoor=25. Layout, IDs 1..22 e limite 128 por lote permanecem. O SDK aceita até 25 e rejeita desconhecidas. Plugins que impõem limite antigo devem ser recompilados.

**AESM0010** protege campos novos, famílias e fechamento de portas, lendo snapshots 1..9 anteriores (incluindo as variantes locais de ecologia/placas). Payloads que combinam ecologia/placas com encantamentos ou documentos sob cabeçalhos 8/9 são recusados mesmo com CRC válido; as antigas variantes locais sem essa combinação continuam legíveis. Antes de atualizar um mundo real, faça backup integral parado; restaurar um binário antigo exige restaurar um backup integral compatível.

Testes: `cargo test --workspace`, parsers SDK, `scripts/ecology_smoke.py` e `bash scripts/check.sh`. Recuperação interrompida cobre terreno, custódia, família e porta no mesmo journal. O cenário UDP prepara apenas arquivos temporários com o processo parado, conecta pelo protocolo 84 e verifica metadata, nascimento, explosão e restart. Resultados da revisão ficam em `docs/validation/ecology.json`. Testes sintéticos não certificam o visual/IA integral do vanilla. Novos benchmarks: **NOT MEASURED**. Windows/Docker e o iPhone original desta revisão: **NOT VERIFIED**.

Referências factuais: PMMP indicado pelo operador, revisão `65274c89ccbe3708e364b063b8c178c6a2ae452d` (protocolo 84, entidades/formatos); Nukkit `8a786e61539ed090392f20159868090003cf8c65` (`BlockDoor`, `LevelEventPacket`: sons 1003/1010/1012; tipos legados de metadata); MiNET `a7adee03574d4b76d926d6d8da09eac8d8e6f9fc` (tipos/dimensões). Essas referências têm implementações incompletas de IA. Os algoritmos Rust e as regras limitadas aqui descritas foram escritos independentemente, sem incorporar PHP/Java/C#; as referências não provam paridade proprietária.
