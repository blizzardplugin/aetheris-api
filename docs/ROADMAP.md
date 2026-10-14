# Roteiro por portas de aceitação

1. Fundação: workspace, configuração, logging, relógio, eventos/tarefas, ABI WASM e testes funcionais do executável.
2. Rede: RakNet 6, perda/reordenação/fragmentação, login ES384 e captura de um cliente 0.15.10 original. Não confundir teste sintético com compatibilidade.
3. Primeiro mundo: chunks históricos 16×16 e altura correta, StartGame, sincronização e spawn comprovados no cliente.
4. Gameplay mínimo: movimento validado, chat/comandos, bloco/inventário básico e persistência crash-safe. Sem mobs/redstone completos na primeira release jogável.
5. API: handles geracionais de Player/World/Entity, CommandSender, ownership unificado de eventos/tarefas/comandos, SDK Rust e exemplos de migração.
6. Confiabilidade comercial: compilação isolada, quotas de CPU/RAM, failure injection, licenciamento por respostas assinadas e grace offline; nenhuma chave privada no servidor.
7. Hospedagem: Pterodactyl prioritário, Docker/systemd e validação em host limpo. Multicraft/AMP após base Linux operacional.
8. Release: stress, fuzz continuado, testes de segurança, cliente real, baseline PocketMine reproduzível e benchmarks publicados com hardware e condições.

Metas experimentais de fundação: 20 TPS alvo; p99 de execução abaixo de 50 ms no cenário definido; zero filas ilimitadas. RSS idle, throughput, carga de chunks, join latency, overhead de eventos de gameplay e densidade de instâncias precisam de medição própria; não são compromissos comerciais até aceitação.

Continuação atual: loaders Anvil/LevelDB limitados, getters Player/World e SDK Rust guest, Lua Linux isolado e cliente de ativação HTTPS implementados. Aceitação iOS original, banco histórico real, API completa PocketMine/SDK (Entity/Inventory/Task/CommandSender), política comercial e release continuam com portas de aceitação próprias. Consulte IMPLEMENTATION_STATUS.md para resultados medidos, sem confundir roadmap com funcionalidades prontas.
