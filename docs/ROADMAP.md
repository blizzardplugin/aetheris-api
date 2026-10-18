# Roteiro por portas de aceitação

IA/drops, orientação/conexão e saúde fracionária ampliados sobre `80b7823`: [contrato e limites reais](gameplay/SPECIES_BLOCKS_COMBAT_PRECISION.md). Próxima aceitação inclui iPhone e carga; a entrega não certifica paridade universal vanilla.

Transição reutilizável por cliente: [comando e guia](world/CLIENT_TRANSITION.md), [skill de adaptação salva](../.agents/skills/aetheris-client-transition/SKILL.md) e [evidência](validation/client-transition.json). O mecanismo prepara backups isolados e registra pendências; homologação usa os plugins reais fornecidos em cada entrega.

## Integração histórica com 5b40850 — publicação autorizada

Atualização funcional sobre `bfc267d0551990cdaad79d3bf0c11ca0a93e4291` e incorporação da revisão documental `5b40850`, com resolução dos conflitos e preservação das entregas locais de líquidos/luz/física e crafting/fundição. Livro integrado: **469 receitas de crafting + 27 de fornalha**, mantendo o prefixo de 161 publicado.

Migração de perfis PHP/identidades, Slapper 1.3.0 API 2, spawners, atributos de entidades, livros/mapas e NBT adicional com persistência conjunta e leitura dos formatos anteriores. Dados de plugins disponíveis ao host; PHP precisa ser portado. Contrato e cotas em [MIGRATION.md](world/MIGRATION.md), evidência integrada em [historical-integral.json](validation/historical-integral.json). A publicação daquela integração foi autorizada; a entrega local posterior de validação de expansão não autoriza novo envio. Resultados e instruções abaixo devem ser lidos na revisão indicada. Cliente original e mundos reais do operador continuam sem validação nesta etapa.


Continuação sobre `8c8ed6a`: NBT de slot até 65535 bytes por biblioteca compartilhada, índice de campos sem equivalente com acesso no SDK, leitura/escrita de dados de plugins no journal, tiles históricas e correção FallingSand/XPOrb/ThrownPotion. Conversor PHP em lote descobre pastas/PHARs/ZIPs e relata recusas/conflitos/dependências. [Contrato](world/MIGRATION.md) e [evidência](validation/historical-completion.json). Compatibilidade universal com PHP, mundos reais do operador e interface original continuam sem certificação.

Estado consolidado sobre `bfc267d`. **Implementado**, **VERIFIED** e **PARTIAL** descrevem aspectos diferentes: existência do contrato, evidência de teste e cobertura do objetivo amplo. Uma aprovação sintética não homologa interface original ou capacidade comercial. O [estado de implementação](IMPLEMENTATION_STATUS.md) conserva a cronologia e as evidências de cada revisão.

| Frente | O que já existe | Próxima porta de aceitação |
| --- | --- | --- |
| Fundação | Workspace Rust, configuração/localização, logs, tick, eventos, tarefas e testes | Manter CI e limites; não há reimplementação da fundação pendente |
| Rede e cliente | RakNet 6/8, protocolo 84, login, streaming, spawn e gameplay; entrada/blocos confirmados anteriormente pelo operador | Retestar revisão atual no iPhone: reconexão, movimento, janelas, montaria, pesca, mapas e metadados; registrar captura sanitizada e confirmação visual |
| Mundo e geração | Flat e geradores próprios por seed, cavernas/minérios, árvores/ravinas, lagos/ruínas; persistência e fontes históricas | Validação local de bordas/expansão/cache e cargas grandes em [EXPANSION_VALIDATION.md](world/EXPANSION_VALIDATION.md); homologar mundos reais/iPhone e tratar geração vanilla como contrato separado |
| Migração | Upgrade nativo e conversão offline limitada Anvil/LevelDB, destino novo, arquivo íntegro, preview, journal e validação | Perfis PHP, Slapper, spawners, estados de entidades, livros/mapas e NBT adicional já convertidos no contrato atual; validar snapshots reais e portar regras de outros plugins |
| Gameplay | Inventário persistente, 469 receitas de crafting e 27 de fornalha, survival, máquinas/contêineres, fluidos/fogo, redstone/pistões e veículos | Cobertura de receitas/drops/regras ainda não certificadas e aceitação das interfaces originais; ver [matriz](gameplay/ITEMS.md) |
| Criaturas e itens especiais | Domesticação/tosa/criação, montaria/equipamento, navegação/ataques, ecologia/aldeias/portas/explosões, pesca, encantamentos, livros/mapas, cura de zumbi-aldeão, tração por anzol, edição de placas e caldeirão | Validar controles/visuais e IA por espécie; os quatro caminhos novos estão no [contrato](gameplay/LEGACY_INTERACTIONS.md) |
| API e SDK | WASM isolado com cotas, eventos canceláveis implementados, comandos, getters/snapshots Player/World e SDK Rust; Lua Linux/Windows x86_64 por processo; APIs históricas nos dois runtimes | Extensão implementa Entity/Inventory/CommandSender, scheduler guest e ponte de eventos; Lua recebe Player/World e decisões canceláveis. Homologar Windows nativo/AppContainer e a revisão no iPhone; recarga pública entre runtimes continua ausente. [Contrato](plugin-api/PLATFORM_EXTENSION.md) |
| Licenciamento | Verificador ES384/cache, identidade da instância e CLI activate/refresh HTTPS | Serviço emissor real, política aplicada ao servidor, renovação supervisionada e provisionamento de credenciais; sem desconexão imediata por indisponibilidade |
| Hospedagem | Docker/healthcheck, Pterodactyl/systemd, adaptadores Multicraft/AMP e pacotes/imagem de release; interface Multicraft 2.5.0 homologada em Linux; importação do template AMP 2.8.0.8 verificada | [AMP: licença necessária para criar a instância e homologar seu ciclo de vida](hosting/PANEL_HOMOLOGATION.md); Windows/Wings/systemd reais e publicação remota quando autorizada |
| Release comercial | Testes automatizados e medições limitadas publicadas por cenário | Stress/fuzz/segurança continuados, p50/p95/p99, RSS/CPU, chunks/join, densidade, recuperação e baseline PocketMine reproduzível; não há release comercial homologada |

## Ordem recomendada

1. Preparar um snapshot real parado, executar o preview de [migração](world/MIGRATION.md) e fechar conversões recusadas com testes próprios. Não implementar interpretação por tentativa nem descartar dados silenciosamente.
2. Fechar lacunas pontuais de gameplay e API preservando os contratos existentes. Separar mudança de código da evidência de interface original.
3. Retestar a revisão integrada no iPhone e nos ambientes de hospedagem, incluindo mundos migrados, reconexão e recuperação.
4. Medir carga e densidade em hardware documentado, comparar uma base PocketMine reproduzível e fechar a política/distribuição comercial.

O alvo é 20 TPS; p99 abaixo de 50 ms é uma meta por cenário, não compromisso universal. Ensaios pequenos existentes não comprovam centenas de instâncias. Benchmark de migração grande e capacidade comercial da revisão integrada: **NOT MEASURED**.

## Escopo e histórico

Somente recursos nativos de MCPE 0.15.10 foram autorizados. Comércio moderno com janela, Wither/Ender Dragon e pacotes posteriores não entram neste roteiro. Não há compatibilidade PHP universal: o conversor offline suporta seu subconjunto documentado.

AESM0010 reúne os novos estados sem colidir com os formatos publicados 8/9; não exige reescrever os geradores existentes nem apagar mundos. Preservar backup integral parado antes de atualizar; downgrade requer restauração compatível. Documentos de etapas anteriores mantêm seus resultados históricos, mas suas listas antigas de pendências não substituem esta tabela.
