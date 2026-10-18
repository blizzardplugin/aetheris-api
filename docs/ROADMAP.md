# Roteiro por critérios de aceitação

Base publicada: **`b525c0a`**. O [estado atual](STATUS_ATUAL.md) reúne recursos, formatos, evidências e limitações. A [cronologia](IMPLEMENTATION_STATUS.md) conserva resultados de revisões anteriores; suas listas antigas de pendências não substituem este roteiro.

| Prioridade | Trabalho | Critério para concluir |
| --- | --- | --- |
| 1 — Cliente original | Retestar iPhone com a revisão integrada: movimento, reconexão, blocos/partículas, combate/absorção, criaturas, montaria e interfaces | Versão/revisão registradas, roteiro executado, captura sanitizada e confirmação visual; `/ready` ou cliente sintético não bastam |
| 2 — Ambientes suportados | Homologar Windows nativo/AppContainer e ciclo de vida nos painéis/hosts restantes | Instalação, início, shutdown, persistência, isolamento e recuperação aprovados no ambiente real; [pendências por painel](hosting/PANEL_HOMOLOGATION.md) |
| 3 — Mundos reais | Validar preview/conversão e uso de snapshots Anvil/LevelDB/Aetheris do operador | Origem preservada, recusas explicadas, custódias/entidades/ticks conferidos e recuperação demonstrada; [migração](world/MIGRATION.md) |
| 4 — Gameplay | Fechar divergências pontuais demonstradas contra as regras da 0.15.10 | Regressão reproduzível, implementação e ensaio de aceitação próprios; não declarar todos os comportamentos vanilla por existência de ovos/itens |
| 5 — Geração | Evoluir geradores próprios e avaliar reprodução vanilla como contrato separado | Identidade/seed preservadas e comparação com referências externas; [Nether atual](world/NETHER_GENERATION.md) e [expansão](world/EXPANSION_VALIDATION.md) não certificam igualdade vanilla |
| 6 — Plugins | Escritas controladas e reload público WASM/Lua implementados; ampliar equivalências demandadas pelos plugins reais | Cleanup de tarefas/listeners/recursos, inicialização e política de rollback verificadas; getters, tarefas, eventos e dados históricos WASM/Lua já existem |
| 7 — Licenciamento comercial | Emissor real, credenciais, política do servidor e renovação supervisionada | Ativação/expiração/revogação e indisponibilidade testadas, sem depender de acesso constante à API; CLI/cache já existem |
| 8 — Release comercial | Stress/fuzz/segurança, desempenho e densidade | Hardware/carga reproduzíveis, p50/p95/p99, CPU/RSS, join/chunks e recuperação; baseline PocketMine e limites comerciais documentados |

O alvo é 20 TPS. p99 abaixo de 50 ms é meta por cenário, não garantia universal. Benchmarks de versões anteriores têm validade no hardware, revisão e carga registrados. A carga comercial de `b525c0a` permanece **NOT MEASURED**.

Recursos já publicados incluem saúde/absorção fracionárias, IA/drops ampliados, orientação/conexão de blocos, cura de zumbi-aldeão, Nether/fortalezas próprios e portais. Não devem reaparecer como módulos inteiramente ausentes. [Contrato de gameplay](gameplay/SPECIES_BLOCKS_COMBAT_PRECISION.md), [matriz de itens](gameplay/ITEMS.md) e [API](plugin-api/PLATFORM_EXTENSION.md).

Somente recursos nativos de MCPE 0.15.10 estão no escopo: comércio moderno com janela, Wither/Ender Dragon e protocolos posteriores ficam excluídos. A geração vanilla idêntica por seed e a compatibilidade universal com PHP continuam ausentes; o conversor suporta o subconjunto documentado.

A transição de um cliente usa [backup/preview e guia](world/CLIENT_TRANSITION.md). Atualizações exigem backup parado; downgrade exige restauração compatível conforme os [formatos](storage/FORMATS.md). Publicar código, gerar um pacote e homologar uma implantação são etapas distintas.
