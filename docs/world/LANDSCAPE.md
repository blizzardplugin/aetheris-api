# Paisagem, água e estruturas próprias

`landscape-v1` compõe nature-v1 e acrescenta lagos e ruínas. Não modifica os cinco geradores anteriores nem reproduz seeds/estruturas vanilla. O preset `config/landscape.toml` usa outro diretório (`data/world-landscape`), seed 12345 e spawn na superfície. Alterar o gerador de um diretório existente continua sendo recusado pelos metadados. Preserve o volume e a configuração de autenticação do operador.

## Geração

Sítios são derivados de hash inteiro por células globais de 128 blocos, com domínios separados. Candidatos são raros, usam jitter limitado e validam toda a base, inclusive a parte que ficará nos chunks vizinhos. Rejeitam terrenos com variação superior a dois blocos e montanhas; o quadrado de proteção de 32 blocos do spawn padrão continua sem essas novas estruturas. Spawn personalizado precisa de avaliação própria. Só o chunk solicitado é escrito, sem gerar vizinhos recursivamente.

Lagos têm raio de seis a nove blocos, profundidade de uma a quatro camadas, fundo de argila e margem de solo/areia. Água usa IDs históricos 8/9, metadata e luz vertical do formato de colunas. O revestimento e a margem fecham a bacia; não há rios/oceanos, erosão ou distribuição vanilla. O halo remove vegetação acima da área populada. Heightmap/skylight são recalculados uma vez por coluna alterada.

Ruínas são estruturas abertas de 7×9 blocos: fundação, piso e paredes parciais de tijolos de pedra normais/musgosos/rachados, com entrada. Não contêm baús, loot, mobs, portas ou block entities. Locais sobrepostos ao lago da mesma célula são rejeitados; o espaçamento mínimo entre células evita cruzamento entre essas estruturas. Padrões usam coordenadas globais e não dependem da ordem de carregamento.

## Água em execução e continuações

A simulação inicial de água deste gerador foi ampliada no motor compartilhado: fontes/fluxos de água e lava, queda, retração, regeneração por duas fontes de água, mistura água/lava, fogo e baldes de jogador/dispenser estão implementados. O consumo de leite também existe no gameplay. [Contrato atual de fluidos/fogo](../gameplay/MECHANICS_CONTINUATION.md) e [física/notificações](../gameplay/LEGACY_PHYSICS_AND_UPDATES.md).

As ações do jogador preservam alcance, inventário e vetos. Fluxo automático não fabrica BlockPlaceEvent de jogador; decisões ambientais usam os eventos de lote documentados. Chunks ausentes congelam bordas, sem provocar geração ilimitada. Timers relativos, ordem de notificações e RNG são persistidos no journal; tempo offline não avança. Os prazos históricos longos da migração possuem limite e representação próprios em [MIGRATION.md](MIGRATION.md).

As cotas atuais são compartilhadas com lava/fogo: fila de 8192, até 16 propostas por passo e varredura incremental de 128 células indexadas. O orçamento limita trabalho, sem garantir fluxo instantâneo sob saturação. Água usa cinco ticks, lava trinta e fogo prazos sorteados de 30..40 ticks. Boiamento/correntes de barcos e contato ambiental estão implementados; isso não certifica física integral de natação nem todas as regras do executável original.

Métricas sem labels por jogador/coordenada: `aetheris_water_updates_total`, `aetheris_water_pending_updates`, `aetheris_inventory_pending_saves`, `aetheris_crafts_total` e `aetheris_crafts_rejected_total`.

## Testes e limites

`cargo test -p aetheris-world -p aetheris-game` verifica fontes, níveis, queda, retração, cotas, lava preservada, eventos canceláveis, geração determinística e invariantes. `scripts/water_smoke.py` usa baldes pelo UDP e reinicia sobre água no spawn; a validação inicial agora usa colisores em vez de exigir air. `scripts/landscape_smoke.py` transmite e recupera 25 chunks por fixture de lago/ruína, com coordenadas derivadas por `landscape_probe`.

A aceitação visual e os detalhes da UI no iPhone original estão **NOT VERIFIED** nesta revisão. O operador adiou essa rodada integrada. Não declarar geração vanilla, todo survival ou todas as mecânicas de itens com base nesses testes.

## Windows com Docker e iPhone

No arquivo ativo `server-ios-active.toml`, preserve rede, `legacy_local`, plugins e demais ajustes. Para **criar outro mundo**, altere somente `[world]`:

```toml
path = "../data/world-landscape"
seed = 12345
generator = "landscape"
spawn_on_surface = true
spawn = [0.5, 4.0, 0.5]
```

O mundo e o inventário do diretório antigo continuam no volume; o novo diretório tem inventários próprios. Não apague o volume. Caso queira continuar no mundo anterior, mantenha o gerador e o path anteriores: baldes e inventário/crafting também funcionam nele.

Após atualizar o código e construir a imagem com o procedimento Docker existente, recrie o container mantendo o volume `aetheris-ios-data` e o bind da configuração ativa. Não repetir builds enquanto o health estiver apenas `starting`; aguarde e consulte logs/readiness. O guia [iOS](../compatibility/IOS.md) mantém o procedimento de conexão e diagnóstico no PowerShell.
