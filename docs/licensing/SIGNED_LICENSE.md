# Licenciamento assinado — contrato v1

Estado atual: verificação offline/cache e **cliente de ativação/refresh HTTPS implementados**. Serviço comercial de emissão, renovação automática e política aplicada ao servidor continuam pendentes.
O módulo `aetheris-licensing` não habilita DRM no servidor, não desconecta jogadores
e não inclui chaves privadas, credenciais de serviço ou chave pública fictícia.

## Contrato de assinatura

O emissor devolve JSON com `schema_version = 1`, `algorithm = "ES384"`, `payload`
e `signature`. Ambos os últimos campos usam base64url sem padding. O payload é o
JSON literal de `LicenseClaims`. A assinatura é ECDSA P-384 / SHA-384, 96 bytes
`r || s`, sobre a concatenação:

```text
bytes ASCII "AETHERIS-LICENSE-V1" + byte NUL + bytes literais do payload JSON
```

Reordenar campos ou reformatar o payload exige uma nova assinatura. A verificação
nunca reserializa claims para construir os bytes assinados. Chaves públicas são
SPKI DER em base64 padrão, fornecidas pelo operador; até quatro raízes permitem
rotação. Não se consulta URL indicada na resposta. Chaves privadas permanecem
exclusivamente no emissor. Envelope máximo: 8192 bytes; payload máximo: 4096 bytes.
Versões, algoritmo, campos desconhecidos/duplicados e valores fora do contrato são
rejeitados. Nenhum conteúdo da resposta deve ser incluído em logs.

Os claims obrigatórios são `schema_version`, `issuer`, `license_id`, `instance_id`,
`generation`, `issued_at`, `not_before`, `expires_at`, `refresh_after`,
`offline_grace_seconds` e `status` (`active` ou `revoked`). Tempos são Unix segundos.
O UUID identifica a instalação sem inspecionar hardware. A geração aumenta por
instância e emissor, inclusive em renovação, mudança de licença e revogação.

## Uso pelo operador e integração

O executável `aetheris-cli` oferece comandos reais independentes do servidor:

```bash
cargo build --locked --release -p aetheris-cli
target/release/aetheris-cli license init --data data/licensing --json
target/release/aetheris-cli license import --config config/licensing.toml --license resposta-assinada.json --json
target/release/aetheris-cli license status --config config/licensing.toml --json
# Com endpoint e variável de credencial configurados:
target/release/aetheris-cli license activate --config config/licensing.toml --json
target/release/aetheris-cli license refresh --config config/licensing.toml --json
```

Copie `config/licensing.example.toml` e forneça as raízes públicas do seu emissor.
A lista de exemplo está vazia intencionalmente: import/status falham até existir
chave pública real; init somente cria/preserva o UUID. `data_path` relativo é
resolvido a partir do TOML. `--data` sobrepõe o caminho em import/status; em init,
ele é obrigatório. `--instance UUID` permite identidade explícita apenas no init.
Arquivos de configuração/resposta são limitados a 16384/8192 bytes antes do parse.

Saída JSON contém operação, UUID, estado e os flags
`online_activation_implemented=true`, `server_policy_applied=false`. Init não
avalia licença já existente e devolve `license_state=null`. Código de saída 0:
init, Active ou OfflineGrace; 2: estado sem autorização; 1: erro de argumentos,
arquivo, configuração ou assinatura. Uma revogação validamente importada é
persistida mesmo que o código retornado seja 2. Sem `--json`, mensagens usam
catálogos separados em PT-BR (padrão) ou en-US, configuráveis no TOML.

```rust,no_run
use aetheris_licensing::{InstanceStore, LicenseVerifier, VerifierConfig};
use std::path::Path;

fn verificar(chave_publica: String, resposta: &[u8], agora: u64)
    -> Result<(), aetheris_licensing::LicenseError>
{
    let verifier = LicenseVerifier::new(VerifierConfig {
        issuer: "identificador-do-seu-emissor".into(),
        trusted_spki: vec![chave_publica],
        max_offline_grace_seconds: 86400,
        clock_skew_seconds: 60,
    })?;
    let mut cache = InstanceStore::open(Path::new("data/licensing"), None)?;
    // O cliente ActivationConfig::activate envia este UUID ao endpoint do operador.
    let _instance_id = cache.instance_id();
    let _estado = cache.accept(&verifier, resposta, agora)?;
    let _estado_offline = cache.evaluate(&verifier, agora)?;
    Ok(())
}
```

As operações do cache fazem I/O bloqueante e fsync: use CLI, startup ou worker,
nunca o tick. A avaliação pura `LicenseVerifier::state` não faz I/O. O módulo
devolve estados; uma política comercial de recusa de novas instâncias/conexões
deve ser definida explicitamente pelo produto. Não existe interrupção automática
do mundo durante indisponibilidade temporária do serviço.

Antes de `refresh_after`, a licença ativa permanece `Active`. Depois, usa
`OfflineGrace` até o menor valor entre a expiração e `refresh_after` mais o mínimo
do grace assinado/local. O limite absoluto é 30 dias. Expiração não recebe skew nem
extensão. Grace esgotado, licença ainda não válida, expiração e revogação têm estados
distintos. Uma revogação assinada prevalece imediatamente quando recebida; não é
possível conhecer uma revogação nova enquanto o serviço está inacessível.

## Persistência e modelo de confiança

O diretório guarda `license-cache.json` e `license.lock`. Na primeira abertura sem
UUID explícito, o SO fornece entropia para UUID v4. Uma instância mantém o lock até
o fechamento. Arquivo existente inválido não é regenerado. Writes usam temporário
exclusivo, fsync, rename e fsync do diretório em Unix. Em Unix, diretório usa 0700 e
arquivos novos 0600; Windows depende da ACL do diretório do operador.
Temporários incompletos não são interpretados como licença. Se um write falhar,
o handle passa a estado incerto e exige reabertura: um erro de fsync após rename
nunca permite servir a resposta antiga ou sobrescrever um watermark mais novo.

O cache preserva resposta assinada e maior relógio observado. Geração inferior é
rejeitada após restart; mesma geração exige payload literal idêntico. Relógio
retrocedendo além de 0..120 segundos configurados falha com diagnóstico, e pequenas
correções não prolongam a validade. Resposta inválida não avança o watermark.
Para rotação de chaves, mantenha a raiz anterior até persistir nova resposta válida.

Este cache **não protege contra administrador local malicioso**, restauração de
snapshot anterior, alteração do relógio privilegiada ou exclusão do diretório.
Os claims continuam exigindo assinatura válida, mas watermark local é proteção
operacional, não contador monotônico seguro. Checagem de symlink evita acidentes
simples, não corridas contra processos com privilégios equivalentes. Não se faz
anti-debugging, fingerprint invasivo nem alteração destrutiva do sistema.

## Validação e trabalho pendente

Testes cobrem assinatura alterada/domínio, instância/emissor/chave incorretos,
payload literal, limites/algoritmo/campos duplicados, validade/grace, revogação,
geração conflitante, restart, relógio, cache corrompido, exclusividade e permissões.
Resultado da execução deve constar em `docs/IMPLEMENTATION_STATUS.md`.

Ainda pendentes: serviço próprio de emissão, refresh automático supervisionado, provisionamento/rotação de credenciais, política aplicada ao servidor, testes de interrupção real de energia e ACL/rename no Windows. O cliente HTTPS abaixo está implementado; isso não significa que um serviço comercial externo já esteja em operação.

## Ativação HTTPS implementada

Configure [activation] como no exemplo TOML: endpoint HTTPS, credential_env e timeout_seconds (1..30). Injete Bearer ASCII 32..1024 bytes pela variável/secret manager; nenhuma credencial literal é gravada em TOML/cache ou impressa em erros. Execute `aetheris-cli license activate --config config/licensing.toml --json`; `refresh` usa a mesma operação.

POST envia JSON `{"schema_version":1,"instance_id":"UUID"}`. Resposta bem-sucedida precisa ser o envelope ES384 v1, com emissor/instância/generation válidos. Redirects/userinfo/query/fragment são recusados, TLS permanece validado e response tem limite 8192 bytes mesmo sem Content-Length. Exceção HTTP só com allow_http_loopback explícito e IP loopback; localhost/DNS/público não é aceito.

Timeout/503/resposta inválida/assinatura incorreta não substitui o cache nem desconecta jogadores. A operação retorna erro operacional e o operador pode consultar license status; o grace é calculado a partir dos claims anteriores. Revogação assinada é persistida e não recebe grace. Cliente bloqueante deve rodar fora do tick/executor async. Não há retry ilimitado, assinatura privada embutida, serviço emissor fictício ou renovação automática anunciada.

Testes com socket HTTP loopback real cobrem ativação assinada, revogação, indisponibilidade preservando grace/cache, resposta excessiva, erro HTTP, assinatura/formato inválidos e políticas de URL. CLI/cliente são implementados; a ativação com um endpoint comercial externo e a política aplicada ao servidor ainda precisam de integração do operador.
