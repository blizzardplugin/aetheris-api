# Primeiro teste jogável — iPhone / Windows Docker

Data do registro: 15/10/2026. Evidência: relato manual do operador na conversa de desenvolvimento, sem acesso remoto ao aparelho. Cliente declarado pelo operador: Minecraft Pocket Edition 0.15.10, iPhone, apenas nome local. Host utilizado: Windows com Docker Desktop; configuração de teste com autenticação `self_signed` e volume persistente. Último commit publicado antes do relato: `a54f8975a23c02236c9688218b889274f404869b`; o hash da imagem efetivamente executada pelo operador não foi coletado. Não atribuir o relato a um binário verificado independentemente.

> consegui entrar (consegui colocar blocos e quebrar blocos)

| Cenário | Estado / evidência |
| --- | --- |
| Entrada no mundo | VERIFIED por relato do operador |
| Colocar blocos | VERIFIED por relato do operador |
| Quebrar blocos | VERIFIED por relato do operador |
| Partículas de quebra | Presença confirmada pelo operador após atualização; atraso intermitente motivou as correções atuais, reteste pendente |
| Catálogo | Nove blocos criativos implementados; não é catálogo completo |
| Geração | Flat preservado; terrain-v1 próprio com relevo por seed verificado sinteticamente, sem vanilla completo nem teste visual original |
| Saída/reconexão | VERIFIED por relato do operador após ativar legacy_local; estabilidade prolongada/suíte integral pendentes |
| Mensagem apresentada | `Login rejeitado: assinatura ou identidade inválida`; imagem fornecida, foto posterior do diagnóstico v2 confirma token da cadeia expirado perante o relógio do servidor, assinatura local válida e tolerância de 30 s |
| Chat, comandos, multiplayer, persistência após reinício | NOT VERIFIED neste relato do cliente original; possuem cobertura sintética em separado |
| Duração, versão do iOS, inspeção independente da versão do app | NOT VERIFIED / não coletadas |
| Compatibilidade integral / release comercial | NOT VERIFIED |

A imagem de rejeição de login não identifica se houve expiração, início de validade futuro, assinatura, cadeia ou skin inválida. O log posterior (`token expirado ou ainda não válido`) identifica a fronteira temporal, mas a versão anterior não distingue suas condições. A foto posterior do [diagnóstico v2](LOCAL_LOGIN.md#reconexão-validade-do-token), às 01:41:54 BRT de 15/10/2026, confirma `expired` na cadeia e assinatura pela chave declarada válida; ver [transcrição](../validation/ios-expired-token.json). Falta conferir os relógios antes de atribuir a causa ao cache do aplicativo. Windows/Docker foram comparados pelo operador (04:58:24Z/04:58:26Z em sequência), sem desvio relevante entre eles. A hipótese de que reabrir o aplicativo renova credenciais é compatível com o relato, mas ainda não foi comprovada. A nova política explícita [legacy_local](LOCAL_LOGIN.md#modo-explícito-para-o-certificado-local-antigo) tolera esse certificado antigo com assinaturas/vínculo da skin preservados e autoridade autodeclarada; testada sinteticamente, ainda sem reteste no iPhone. O diagnóstico continua mostrando a expiração real mesmo quando o operador escolhe a nova política; ele não prova aceitação integral da sessão.

## Próximo teste no Windows

Após reproduzir a saída e nova tentativa, executar no PowerShell normal:

```powershell
docker logs --since 5m aetheris-ios 2>&1 | Select-String "Login rejeitado"
```

Compartilhar apenas a linha com `error`, sem JWT, skin ou identificadores. Conferir separadamente quebra com partículas/som, reconexão imediata e após alguns minutos, chat `/ola`, persistência depois de shutdown limpo e um segundo jogador. Anotar commit/imagem e duração. Não é necessário apagar volume ou recriar mundo para coletar o erro atual.

O registro manual não altera os campos globais `client_compatibility_verified` e `gameplay_ready`, nem transforma os relatórios de clientes sintéticos em evidência original.

## Reteste posterior e nova entrega

O operador apresentou logs com LegacyLocal ativo e cinco health checks bem-sucedidos; depois informou “tudo ok”, seguido de teleporte/travamento ao andar/pular e voar e atraso em partículas/colocação. Isso confirma o reteste local de reconexão e a presença de partículas, mas identifica pendências de gameplay. A entrega consolidada de movimento/interação e terrain precisa de novo reteste; ver ../gameplay/CREATIVE.md, ../world/TERRAIN.md e ../validation/gameplay-terrain.json. Não confundir o benchmark sintético com medidas do aparelho.
