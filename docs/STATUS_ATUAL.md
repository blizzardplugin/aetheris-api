# Estado atual — Aetheris Enterprise

Consolidado em 18/10/2026 integrando a base **`b9f3c0f`** com as escritas controladas e a recarga pública SDK/API. Esta página resume o estado vigente; [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md) preserva a cronologia e as evidências de cada entrega. Listas de ausências em registros históricos descrevem aquelas revisões.

**Implementado** indica código funcional no contrato e nas cotas citados. **VERIFIED** exige a evidência indicada; testes sintéticos não homologam o iPhone. **PARTIAL** indica cobertura incompleta do objetivo amplo. **NOT VERIFIED** e **NOT MEASURED** indicam, respectivamente, ausência de validação ou de medição para a revisão em questão.

## Recursos e limites atuais

| Frente | Implementação publicada | Limite ou aceitação pendente |
| --- | --- | --- |
| Rede e núcleo | Rust, alvo de 20 TPS, RakNet 6/8, protocolo 84, login, chunks/spawn, movimento, chat, comandos, métricas e shutdown | Reteste da revisão atual no cliente original; 20 TPS não é garantia universal |
| Inventário e survival | 577 variantes/304 IDs, 469 receitas de crafting e 27 de fornalha, inventário/armadura/hotbar, estações/contêineres, mineração e journal | Interfaces originais e equivalência integral das regras vanilla não certificadas; [matriz](gameplay/ITEMS.md) |
| Combate e física | Saúde/absorção em 1/10000 de ponto, bônus fracionários, armadura/efeitos, críticos condicionais, projéteis, queda e interações de movimento | Eventos legados de dano mantêm amount u8; sequência RNG, XP exato por contexto e toda a física vanilla não certificados; [contrato](gameplay/SPECIES_BLOCKS_COMBAT_PRECISION.md) |
| Criaturas | Domesticação/criação/tosa, montaria/equipamento, navegação/ataques, enderman/blocos, aldeias/portas/explosões, cura de zumbi-aldeão, predação/fuga e repouso de morcegos | IA vanilla integral e visuais/controles no iPhone não homologados; [criaturas](gameplay/MOBS.md), [ecologia](gameplay/ECOLOGY.md) |
| Blocos e ambiente | Slabs superiores/duplas, cantos de escadas, eixos de pilares e formas conectadas; agricultura, clima/neve, líquidos/fogo, iluminação, redstone/pistões e veículos | Cobertura universal de regras/visuais continua parcial; contratos por recurso em [ITEMS.md](gameplay/ITEMS.md) |
| Mundos e dimensões | Flat e geradores próprios por seed; cavernas/minérios, árvores/ravinas, lagos/ruínas e clima; Nether próprio com fortalezas; portais Overworld/Nether | Reprodução vanilla pela mesma seed não implementada; [Nether](world/NETHER_GENERATION.md), [portais](gameplay/DIMENSIONS_AND_PORTALS.md), [expansão](world/EXPANSION_VALIDATION.md) |
| Migração | Upgrade Aetheris e conversão offline Anvil/LevelDB; perfis/entidades/contêineres/ticks/documentos convertíveis, arquivo integral e preview | Tags/regras sem equivalente são recusadas ou preservadas conforme contrato; mundos reais do operador precisam de aceitação; [migração](world/MIGRATION.md) |
| WASM e Lua | Player/World/Entity/Inventory/CommandSender, comandos/permissões, tarefas, eventos/decisões e dados históricos nos dois runtimes | Vinte escritas controladas e recarga pública do grafo WASM/Lua implementadas ([contrato](plugin-api/CONTROLLED_WRITES_AND_RELOAD.md)); sem execução PHP universal; Windows nativo ainda exige validação; [plataforma](plugin-api/PLATFORM_EXTENSION.md), [Lua](plugin-api/LUA.md) |
| Operação | Docker, systemd/Pterodactyl, adaptadores Multicraft/AMP e empacotamento de releases | Aceitação por painel/OS é específica; licença AMP bloqueia criação/homologação completa da instância; [painéis](hosting/PANEL_HOMOLOGATION.md) |
| Licenciamento | Assinaturas ES384, cache, identidade e CLI activate/refresh HTTPS | Emissor comercial real, política aplicada ao servidor, renovação supervisionada e provisionamento de credenciais permanecem pendentes |
| Release comercial | Testes automatizados e relatórios de cenários delimitados | Não há release comercial homologada nem capacidade/densidade universal comprovada |

O alvo autorizado permanece **MCPE 0.15.10 nativa**: comércio moderno com janela, Wither/Ender Dragon e protocolos posteriores não estão no escopo. PHP/PHAR pode ser convertido offline apenas no subconjunto documentado; o servidor não executa PHP.

## Persistência e atualização

Leitura atual: **AEIN0001..0009**, **AECT0001..0007**, **AETX0001..0009** e **AESM0001..0015**. O escritor escolhe a versão necessária aos campos presentes. Saúde decimal de jogador exige AEIN0009/AETX0009; saúde de entidade, absorção decimal e repouso de morcego exigem AESM0015. AETR0001 protege a custódia de portais. [Layout e compatibilidade](storage/FORMATS.md).

Faça backup integral com o servidor parado antes de atualizar. Downgrade exige restauração integral de backup compatível; editar cabeçalhos ou apagar somente snapshots pode perder estado. Fontes históricas em uso são somente leitura, com alterações no overlay; conversão offline para destino novo é uma operação distinta.

## Evidência mais recente

[SDK/API integrado](validation/sdk-writes-reload-integration.json): suíte completa exit 0, **836 testes Rust, 19 parsers SDK e 51 testes Python**, fmt, Clippy, release e guests. UDP real confirmou permissões, saúde fracionária na rede/save, rollback e troca WASM→Lua→WASM com inventário preservado. [Log integral](validation/sdk-writes-reload-integration-check.txt).

[Relatório de gameplay](validation/gameplay-completion.json), referente ao código de `b525c0a`: **826 testes Rust, 19 parsers SDK e 51 testes Python**, fmt, Clippy estrito, build release/guests WASM e cenários UDP/CLI. Saúde 19,9375 → 18,6875 foi conferida na rede e após reinício.

A execução inicial de `scripts/check.sh` parou numa premissa antiga do cenário de domesticação: o lobo selvagem passou a caçar a ovelha. Após corrigir a sequência do cenário, a repetição e os comandos restantes passaram. O relatório preserva os códigos de saída e os três logs; não representa uma execução única sem falhas. A revisão documental não recompila nem homologa novamente o motor.

O operador confirmou anteriormente entrada, colocação/quebra, reconexão local e partículas no iPhone. [Registro manual](compatibility/IOS_FIRST_PLAYABLE.md). Isso não aprova interfaces, mecânicas e estabilidade desta revisão. Windows nativo, CI remota e benchmarks de carga desta revisão permanecem **NOT VERIFIED / NOT MEASURED**. Resultados históricos de hardware/cenários distintos não devem ser somados como se fossem uma única medição.

## Próximas aceitações

1. Retestar a revisão no iPhone: reconexão, andar/pular/voar, blocos/partículas, slabs/escadas/conexões, saúde/absorção, montaria, criaturas e janelas. Usar o [roteiro original](compatibility/ORIGINAL_CLIENT.md) e registrar versão, revisão e captura sanitizada.
2. Validar Windows nativo e implantação nos painéis suportados; documentar as restrições de licença/acesso a cada ambiente.
3. Exercitar cópias paradas de mundos reais, analisar recusas do preview e conferir a recuperação após migração.
4. Medir CPU/RSS, tick p50/p95/p99, join, chunks, plugins e densidade em hardware descrito; manter baseline PocketMine reproduzível.
5. Implementar as lacunas funcionais identificadas por esses ensaios, a operação comercial de licenças; reload público entre runtimes já implementado no contrato SDK/API, com critérios próprios de aceitação.
