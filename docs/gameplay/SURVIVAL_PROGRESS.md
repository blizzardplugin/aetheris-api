# Continuação de survival: física, alimentos, drops e melee

> **Registro histórico.** Este texto registra uma etapa anterior de progressão; custos, poderes, equipamentos e sistemas posteriores devem ser conferidos na [matriz atual](ITEMS.md) e em [ENCHANTMENTS_AND_ANVIL.md](ENCHANTMENTS_AND_ANVIL.md).

Base `e6fe55f`, protocolos MCPE 0.15.10/84 preservados. Journal AETX0001, formatos de jogador v1/v2 e block entities não foram alterados. Baús, fornalhas e transferências da base continuam com o mesmo fluxo de persistência.

## Ativação

Dentro da seção `[gameplay]` **já existente** do seu TOML, ajuste/adicione as opções. Não crie outra seção nem substitua autenticação/caminhos/volumes:

```toml
game_mode = "survival"
pvp = true
```

`pvp` é **false por padrão**. Habilitá-lo permite melee entre jogadores vivos em survival. Jogadores criativos são imunes e não atacam por essa rotina. Não há comando de jogador para habilitar PvP ou conceder itens nesta base. Sem a opção, o servidor mantém o comportamento anterior de combate desativado.

## O que mudou

Baús têm colisor local X/Z 0,0625..0,9375 e altura 0,9475, conferidos na referência histórica indicada pelo operador (`65274c89ccbe3708e364b063b8c178c6a2ae452d`, Chest). Baú simples e metades de duplo compartilham essa forma. AABB do jogador, colocação e startup usam contato com tolerância de 0,001; não assumem cubo inteiro. Isso corrige o servidor rejeitar pés apoiados na tampa fracionária. O valor da referência ainda precisa de confirmação no aparelho original.

Sopas de cogumelo/beterraba e ensopado de coelho devolvem uma tigela no mesmo commit de consumo. A cópia do inventário, incluindo resíduo, passa pelo evento Consume antes de confirmar fome/saturação. Funções de alimento agora validam metadata: salmão cozido e peixe-palhaço têm nutrição distinta. Beterraba/cenoura dourada funcionam; cenoura, batata assada e porco cru tiveram saturação corrigida pela referência consultada. O catálogo anuncia 577 variantes (quatro variantes de peixe a mais), mantendo 304 IDs.

Baiacu, carne podre, olho de aranha, batata venenosa e maçãs douradas com efeitos continuam sem consumo completo implementado; recebem o tratamento de uso pendente. Frango cru mantém a nutrição básica pré-existente, mas a chance de fome permanece pendente do sistema de efeitos. Não há cura/efeito mágico fictício.

Estante devolve três livros, argila quatro bolas, melão três fatias, glowstone duas unidades de pó, farmland/mycelium/path retornam terra. Distribuições variáveis usam o **mínimo determinístico**, como os drops de lápis/redstone anteriores; ainda não é a tabela vanilla completa. Coleta continua diretamente na mochila, com espaço/listeners verificados antes de quebrar o bloco, sem entidade de item no chão. Armadura segurada deixa de perder durabilidade na mineração; espada gasta duas unidades em blocos não instantâneos. Trocar equipamento cancela progresso de mineração/consumo, mesmo ao trocar de volta para o mesmo item.

## Combate autoritativo

- Interact `0x21` recebe somente ação u8 e EID BE64; não recebe dano, arma ou coordenadas de acerto do cliente. Ação 2 é ataque; demais interações não implementadas seguem recusadas sem criar efeito.
- Alvo precisa estar vivo, spawned, visível no conjunto de chunks do agressor, na mesma instância de mundo e em survival. EID inexistente, próprio ou criativo não autoriza ataque.
- Alcance de até três blocos dos olhos ao AABB do alvo. Visão amostrada a cada 0,05 bloco em chunks residentes (até 128 amostras); obstáculos ou falta de chunk impedem dano. Não é um sistema completo de anti-cheat/lag compensation.
- Intervalo monotônico mínimo de 500 ms por agressor; o invulnerability window de dano de dez ticks também vale para a vítima. Burst de pacotes não aumenta a cadência.
- Tabelas básicas históricas: espada madeira/ouro 5, pedra 6, ferro 7, diamante 8; outras ferramentas têm tabelas próprias. Dano padrão de item não ofensivo é 1. Sem críticos/encantamentos/projéteis/knockback.
- Cada ponto de armadura reduz 4% do dano, até 20 pontos, preservando frações com resolução de 1/10000 de ponto ([contrato](SPECIES_BLOCKS_COMBAT_PRECISION.md)). Equipamento é desgastado/quebrado após consulta aos plugins. Não há defesa retroativa depois de uma peça quebrar nesse golpe.
- EntityDamageEvent nativo identifica o agressor em DamageCause::PlayerAttack. Os lotes Combat=7 da arma e da armadura são todos autorizados antes de mudar inventário/saúde. Veto/trap/erro/cota impede o golpe inteiro; interfaces são corrigidas. A ponte atual disponibiliza Damage=15 e Death=16 em WASM/Lua; amount legado permanece inteiro conforme [o contrato de precisão](SPECIES_BLOCKS_COMBAT_PRECISION.md).
- Saúde/equipamentos de ambos entram no mesmo fluxo de checkpoint/journal. Confirmação visual ainda pode anteceder fsync, conforme o contrato anterior. Morte mantém inventário e exige respawn autoritativo.

## Aceitação no iPhone

Ainda **NOT VERIFIED**. Use uma instalação de teste com o TOML/volume do operador preservados e registre o hash do executável e a versão do cliente. A automação sintética não substitui estes passos:

1. Criar/colocar baú simples, caminhar ao redor, pular e ficar em cima, depois sair sem teleporte/correção recorrente.
2. Abrir, dividir/mover pilhas, fechar/reabrir e repetir com baú duplo; conferir ambas as metades após reinício ordenado.
3. Abrir fornalha, inserir combustível/entrada, observar progresso e retirar resultado; conferir estado após reinício.
4. Consumir sopa com fome, confirmar animação e tigela devolvida sem duplicação; trocar de item durante consumo deve cancelar.
5. Com duas pessoas e pvp explícito, testar melee em survival, bloqueio por parede/distância, desgaste/defesa, morte/respawn e persistência. Criativo deve permanecer imune.

Falha física/gestual precisa de captura e reprodução antes de declarar compatibilidade integral. Outros contêineres, mobs, drops físicos, XP, combate avançado, efeitos, redstone/agricultura e survival completo continuam pendentes. Resultados automatizados desta entrega ficam em `docs/validation/survival-progress.json`.
