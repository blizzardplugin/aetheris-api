# Paisagem, água e estruturas próprias

`landscape-v1` compõe nature-v1 e acrescenta lagos e ruínas. Não modifica os cinco geradores anteriores nem reproduz seeds/estruturas vanilla. O preset `config/landscape.toml` usa outro diretório (`data/world-landscape`), seed 12345 e spawn na superfície. Alterar o gerador de um diretório existente continua sendo recusado pelos metadados. Preserve o volume e a configuração de autenticação do operador.

## Geração

Sítios são derivados de hash inteiro por células globais de 128 blocos, com domínios separados. Candidatos são raros, usam jitter limitado e validam toda a base, inclusive a parte que ficará nos chunks vizinhos. Rejeitam terrenos com variação superior a dois blocos e montanhas; o quadrado de proteção de 32 blocos do spawn padrão continua sem essas novas estruturas. Spawn personalizado precisa de avaliação própria. Só o chunk solicitado é escrito, sem gerar vizinhos recursivamente.

Lagos têm raio de seis a nove blocos, profundidade de uma a quatro camadas, fundo de argila e margem de solo/areia. Água usa IDs históricos 8/9, metadata e luz vertical do formato de colunas. O revestimento e a margem fecham a bacia; não há rios/oceanos, erosão ou distribuição vanilla. O halo remove vegetação acima da área populada. Heightmap/skylight são recalculados uma vez por coluna alterada.

Ruínas são estruturas abertas de 7×9 blocos: fundação, piso e paredes parciais de tijolos de pedra normais/musgosos/rachados, com entrada. Não contêm baús, loot, mobs, portas ou block entities. Locais sobrepostos ao lago da mesma célula são rejeitados; o espaçamento mínimo entre células evita cruzamento entre essas estruturas. Padrões usam coordenadas globais e não dependem da ordem de carregamento.

## Água em execução

Baldes de água podem colocar fontes; baldes vazios podem recolher fontes. O servidor valida item selecionado, distância, chunk enviado, destino e cota de ações. BlockPlace/BlockBreak nativo e WASM podem cancelar a operação antes da alteração. O fluxo automático não emite eventos de colocação de jogador; um BlockSpreadEvent público ainda não existe. Em criativo, despejar mantém o balde cheio; recolher muda o balde vazio para cheio. Leite e lava continuam sem mecânica de balde.

A simulação básica usa fonte metadata 0, níveis horizontais 1..7 e queda metadata 8. Espalha sobre apoio sólido, cai e retrai fluxos quando perdem a fonte. Não cria fontes infinitas a partir de duas fontes. Só substitui ar/vegetação simples/água; lava e blocos sólidos não viram água. Gravidade/boiamento completos, natação, correntes sobre entidades, drops de plantas, mistura com lava e regras vanilla completas **não estão implementados**. Survival agora possui orçamento de oxigênio e dano por afogamento no servidor; sincronização dedicada da barra de oxigênio continua pendente. Ver [survival e contêineres](../gameplay/SURVIVAL_CONTAINERS.md).

Cada tick processa até 16 células de fluxo; atraso mínimo de cinco ticks, fila explícita de até 8192 células e scans de até 1024 blocos por tick. Sob pressão, scans retomam trabalho nos chunks residentes e o servidor informa adiamento; não existe garantia de atualização imediata para muitos fluxos simultâneos. Chunks ausentes congelam a borda em vez de provocar geração ilimitada. Ao carregar um chunk, fontes/fluxos persistidos e fronteiras vizinhas são reativados incrementalmente. A fila é transitória; blocos/níveis ficam no overlay .aech. Não persistimos um relógio global de fluidos.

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
