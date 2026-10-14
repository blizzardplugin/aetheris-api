# Segurança e modelo de falhas

A integração de login, mundo e gameplay foi validada com cliente sintético; não há aprovação do cliente original nem release comercial. Não inferir compatibilidade/escala de bind ou health.

O código do projeto proíbe unsafe. Dependências, JIT e SO têm riscos próprios. WASM não tem WASI/filesystem/rede; possui memória, stack, tabela e fuel limitados. Traps são contidos, mas OOM/abort, falha de runtime/disco/OS e compilação JIT hostil não são universalmente recuperáveis. Isolamento externo de compilação e Lua permanecem pendentes.

Trusted verifica ES384, raízes configuradas, tempos e cadeia de delegação. SelfSigned aceita assinaturas autocertificadas sem autenticar nome/UUID de conta. Tokens de prefixo não sobrescrevem extraData; x5u nunca é baixado. JWT, skin e token administrativo não são registrados. UDP legado não tem criptografia; assinatura de bearer JWT não impede replay/captura em rede hostil. Não declarar equivalência com autenticação Microsoft/Xbox atual.

Movimento, alcance, AABB simplificada, inventário criativo e eventos canceláveis controlam decisões. Não confiar em onGround, EntityID, source do chat ou stack recebido. Survival/PvP/crafting/NBT arbitrário não foram implementados.

World lock é exclusivo. Checksum e limite de arquivo detectam corrupção; dados inválidos não são regenerados silenciosamente. Replace/fsync protegem contra write parcial; existe janela de perda de mutações ainda não persistidas. Shutdown reporta erro se dirty writes não concluírem. Testes de temporário/truncamento/checksum não substituem fault injection de energia/OS.

HTTP é loopback por padrão. Bind público exige token real; health/readiness são mínimos e públicos. Usar rede privada/TLS e secret manager para acesso remoto. Logging é não bloqueante, limitado e contabiliza perdas por overflow.

Vulnerabilidades: canal privado acordado com mantenedores. O author example.invalid do egg é metadata de exemplo, não contato de suporte. Não há SLA ou certificação publicados.
