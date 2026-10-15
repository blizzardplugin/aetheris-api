# Login local no iOS e diagnóstico sem nova compilação

O operador informou MCPE 0.15.10 com apenas nome local. Em 15/10 confirmou entrada/colocação/quebra no iPhone; ver [registro manual](IOS_FIRST_PLAYABLE.md). Os erros e orientações abaixo preservam o diagnóstico anterior; há rejeição intermitente na reconexão, ainda dependente do log específico. Após corrigir RakNet 8, o login chegou à autenticação e o log mostrou `assinatura ES384 inválida`. O verificador atual descarta falhas durante a busca da cadeia: esse erro isolado não demonstra que houve uma assinatura criptograficamente incorreta. Não foi fornecido JWT do cliente e ele não deve ser publicado.

`trusted` exige cadeia ancorada nas raízes configuradas. Uma identidade somente local pode não oferecer essa cadeia. `self_signed` é uma opção explícita para identidade autodeclarada: ainda exige prova de posse da chave, assinatura da skin, formato e tempos aceitos, mas não autentica nome/UUID como conta Mojang/Xbox e não concede privilégio administrativo. Não há fallback automático. O padrão distribuído continua `trusted`.

## Teste de configuração no Windows

O operador pode testar o modo local na imagem já compilada. PowerShell normal:

```powershell
docker cp aetheris-ios:/srv/aetheris/config/server.toml .\server-ios.toml
notepad .\server-ios.toml
```

No bloco `[authentication]`, alterar somente `mode = "trusted"` para `mode = "self_signed"`, salvar como UTF-8 sem BOM e fechar o editor. Aplicar:

```powershell
docker cp .\server-ios.toml aetheris-ios:/srv/aetheris/config/server.toml
docker restart --timeout 20 aetheris-ios
docker inspect --format "{{.State.Health.Status}}" aetheris-ios
```

Aguardar `healthy` e repetir a conexão. Isso preserva o volume do mundo. A configuração sobrevive a restart, mas uma futura remoção/recriação do container exige reaplicar esse arquivo ou montá-lo explicitamente. Para restaurar a política anterior, voltar `mode` para `trusted`, copiar e reiniciar da mesma forma. Não é necessário recompilar.

## Inspeção categórica opcional

Se a rejeição continuar, `scripts/login_diagnostics.py` observa um login em memória na mesma rede do container. Não grava pcap, JWT, conteúdo dos claims, chave, nome, UUID, chat ou skin. Só imprime nomes fixos de campos, booleanos e resultados de verificação criptográfica. Usa no máximo quatro observadores com reassembly limitado; encerra no primeiro login decodificável ou em 120 segundos.

Depois de `git pull --ff-only origin main`, na raiz do checkout Windows:

```powershell
docker run --rm --network container:aetheris-ios --cap-add NET_RAW --mount "type=bind,source=$((Get-Location).Path),target=/work,readonly" -w /work python:3.13-slim sh -c "pip install --no-cache-dir -r scripts/requirements-test.txt >/dev/null && python -u scripts/login_diagnostics.py --config config/server.toml"
```

Essa ferramenta baixa uma imagem Python e uma dependência, sem compilar o servidor. Esperar `Aguardando uma tentativa de login`, tentar conectar e revisar somente o JSON categórico. O script usa as raízes do arquivo indicado ou a raiz pública histórica padrão, não lê segredos do processo e não altera a política do servidor. Para configuração personalizada, fornecer cópia local sem segredos que preserve apenas as raízes públicas relevantes. A captura Linux requer AF_PACKET/NET_RAW; o Python é executado dentro do Docker, não no Windows.

`trusted_root_signature_valid` significa verificação matemática da assinatura com uma raiz, não aceitação integral da cadeia. `declared_key_signature_valid` pode ser verdadeiro para uma identidade autodeclarada. Ausência de `nbf`/`exp`, falha de vínculo da skin e diferenças de formato precisam ser investigadas separadamente. Nunca declarar conta autenticada nem compatibilidade integral a partir desses metadados.

## Reconexão: validade do token

O operador forneceu rejeição em 15/10/2026 às 01:29:37 BRT (04:29:37Z), com `token expirado ou ainda não válido`. A versão anterior também usa esse erro para intervalo inconsistente; o log identifica a fronteira temporal, mas não qual condição falhou. Reabrir o aplicativo permite entrar segundo o relato: reutilização de credencial é hipótese, não causa comprovada. Não há evidência de falha da assinatura nessa tentativa.

O diagnóstico v2 distingue `time_status` = `expired`, `not_yet_valid`, `invalid_interval`, `incomplete`, `invalid_type`, `absent` ou `valid`. Usa `clock_skew_seconds` do TOML (0..120, padrão 30), inclui horário UTC da observação e nunca imprime os valores nbf/exp. `absent` no token de skin é permitido pelo verificador quando ambos os campos estão ausentes; o token da cadeia precisa do intervalo completo. A classificação temporal sozinha não autentica uma assinatura/cadeia.

Na instalação Windows já utilizada, a configuração efetiva é `server-ios-active.toml`. PowerShell normal, sem reiniciar o servidor nem recompilar Rust:

```powershell
Set-Location "$env:USERPROFILE\aetheris-api"
git pull --ff-only origin main
docker run --rm --network container:aetheris-ios --cap-add NET_RAW --mount "type=bind,source=$((Get-Location).Path),target=/work,readonly" -w /work python:3.13-slim sh -c "pip install --no-cache-dir -r scripts/requirements-test.txt >/dev/null && python -u scripts/login_diagnostics.py --config server-ios-active.toml"
```

Esperar `Aguardando uma tentativa de login`; repetir a tentativa que falha **antes de fechar completamente o aplicativo** e compartilhar o JSON categórico. Isso preserva a evidência da credencial reutilizada, sem publicá-la. Se o prazo de 120 segundos terminar, a ferramenta pode ser executada novamente. Não coleta outros clientes depois do primeiro login decodificado.

Se `expired`, conferir relógios antes de atribuir o problema ao cache; com relógios corretos, renovar a sessão fechando completamente o jogo e reabrindo. Se `not_yet_valid`, conferir data/hora automáticas no iPhone, Windows e relógio do Docker/WSL; diferença de fuso na apresentação não é diferença do instante UTC. Se `invalid_interval` ou tipo/campos incorretos, investigar o contrato observado. Não aumentar tolerância sem medir o desvio nem desativar verificação de tempo como correção automática.

Foto posterior fornecida pelo operador: observação em 15/10/2026 às 01:41:54 BRT (04:41:54Z), protocolo 84, tolerância 30 s, um token da cadeia com `time_status: expired`, `declared_key_signature_valid: true`, `trusted_root_signature_valid: false`. A skin fornecida separadamente tem assinatura correspondente à chave da cadeia e não possui tempos opcionais. A rejeição temporal está na cadeia. A validade do relógio Docker frente ao instante real não foi comprovada; conferir relógios é o próximo passo. Não aceitar tokens expirados automaticamente como solução. [Evidência transcrita](../validation/ios-expired-token.json).

No iPhone: Ajustes → Geral → Data e Hora → Automaticamente. No Windows: Configurações → Hora e idioma → Data e hora → Definir horário automaticamente → Sincronizar agora. Comparar também o relógio do Docker, pelo PowerShell normal:

```powershell
[DateTime]::UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ")
docker exec aetheris-ios date -u +%Y-%m-%dT%H:%M:%SZ
```

Os dois resultados devem representar aproximadamente o mesmo instante; o iPhone em horário de Brasília mostra três horas a menos que UTC. Uma diferença de poucos segundos entre comandos é esperada. Se estiverem sincronizados, fechar completamente o Minecraft no seletor de aplicativos, abrir e entrar; depois repetir saída/reentrada para separar renovação de credencial e falha persistente. Fechar/reabrir é contorno informado pelo operador, não correção definitiva no servidor.

## Validação

- Treze testes Python usam assinaturas ES384 reais para cadeias confiáveis/autodeclaradas, skin adulterada, campos de tempo, limites de tolerância/intervalo/tipo, política local sem raízes, envelopes inválidos, fragmentação e não exposição de conteúdo.
- Teste de processo nativo com configuração `self_signed`, RakNet 8 e cliente sintético assinado separado da raiz histórica: login, StartGame e spawn do mundo. Não equivale ao teste com iPhone.
- Login local/entrada/colocação/quebra no iPhone: confirmados por relato do operador. Diagnóstico da falha confirmado por foto (`expired` na cadeia); sincronização dos relógios, correção definitiva e compatibilidade integral: NOT VERIFIED.
- O verificador distingue intervalo inválido, token expirado e token ainda não válido nos logs; a configuração e a rejeição de credenciais inválidas permanecem ativas. Reutilização de credencial local e renovação assinada têm teste de regressão.
