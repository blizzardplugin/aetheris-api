# Política comercial independente

Implementa o modelo definido pelo operador: **R$ 50,00 (BRL 5000 centavos), pagamento único, sem compartilhamento/redistribuição da API a outras pessoas**. Não acrescenta assinatura mensal, limite de jogadores ou limite de instâncias ao exemplo padrão.

Esta CLI avalia autorização comercial e produz uma decisão JSON. Não altera inicialização, tick, plugins, inventários, mundos ou jogadores do servidor. Usa diretamente `LicenseVerifier`/`InstanceStore` de `aetheris-licensing`, sem modificar seu formato assinado, cache ou código. O pacote tem workspace e lockfile próprios; o Cargo.toml/Cargo.lock da engine não são alterados.

## Execução

```bash
source scripts/dev-env.sh # no ambiente cloud preparado; ou use sua toolchain Rust
cargo build --locked --manifest-path tools/commercial-policy/Cargo.toml --release
# Copie policy.example.toml para um arquivo privado do operador; configure
# issuer, trusted_spki e o vínculo da license_id real já autorizada ao plano.
tools/commercial-policy/target/release/aetheris-commercial-policy check \
  --config /caminho/policy.toml --license /caminho/resposta-assinada.json \
  --data /caminho/estado-comercial --instance UUID-REAL \
  --players 0 --instances 1 --purpose run_server
```

A licença é um envelope ES384 real do contrato v1 existente. Nenhuma chave de produção é gerada/embutida. Configuração vazia de chaves falha. O UUID informado deve ser a instância da resposta assinada. O diretório `--data` é explícito e pode ser dedicado à ferramenta; não aponte para um diretório de mundo. O cache existente é reutilizado pelo tipo público, com lock, gravação atômica, geração monotônica, revogação persistida e controle de retrocesso do relógio. Configuração e envelope são lidos com limites antes do parse. CLI não recebe chave privada ou credencial de cobrança.

`--purpose redistribute_api` produz recusa explícita. `--feature api` avalia um recurso definido no plano. O plano não pode ser escolhido na linha de comando: ele vem do vínculo entre a **license_id autenticada** e o plano do operador. Sem vínculo, a decisão recusa autorização. As regras locais não são claims assinados do emissor: o arquivo de política deve ser controlado pelo operador confiável.

Códigos de saída: **0** = licença/consumo autorizam início e recurso solicitado; **2** = decisão comercial de recusa; **1** = configuração, argumentos, assinatura, cache, relógio ou I/O inválidos. Chegar à capacidade de jogadores permite manter/iniciar o processo, mas `allow_new_sessions=false`; consulte esse campo para admissão. Limites só existem se forem explicitamente adicionados ao plano. `--instances` inclui a candidata e deve ser maior que zero. As contagens são observações fornecidas por um operador/orquestrador confiável; a ferramenta não mede concorrência global.

## Regras implementadas

- Active permite uso conforme o plano. OfflineGrace respeita exatamente os limites assinados/locais do verificador existente; o exemplo permite continuidade durante esse período.
- Licença ainda não válida, expirada, revogada ou grace esgotado recusa início/admissões. Revogação recebida não ganha tolerância offline. Uma resposta antiga não desfaz revogação no cache.
- Nenhuma decisão desconecta sessões existentes: `keep_existing_sessions=true`, `server_policy_applied=false`. A integração futura com a engine/orquestrador precisa consumir a decisão explicitamente.
- `currency=BRL`, `price_minor=5000`, `billing=one_time` e proibição de redistribuição são validados. Alterar para mensalidade, outro preço ou permitir compartilhamento é rejeitado nesta versão.
- `payment_verified=false`: assinatura autentica uma licença, não prova uma transação bancária. O operador/emissor deve vincular somente compras realmente autorizadas.

O preço único não transforma certificados de ativação em infinitos: o contrato v1 atual tem `expires_at`/refresh finitos. Renovação técnica deve ocorrer sem nova cobrança nesse modelo; nenhum fluxo de cobrança recorrente foi implementado. A CLI não cria um direito de uso novo quando um certificado expira.

## Limites e próximos passos

Serviço de emissão/provisionamento, confirmação de pagamento, renovação técnica automática, gestão de compradores e detecção de uso concorrente entre máquinas não foram implementados nesta etapa. Copiar um cache/UUID ou alterar a política com acesso administrativo não é impedido pelo verificador local; impedir compartilhamento exige um emissor/orquestrador com controle central de concessões. Não há fingerprint invasivo ou alegação de proteção absoluta contra cópia.

O `LICENSE` principal foi conciliado nesta integração com o preço único e a regra de não compartilhamento. A identificação contratual do titular e de cada comprador deve constar do registro comercial correspondente. A proibição se refere à redistribuição dos componentes próprios da API; dependências e plugins de terceiros preservam seus direitos/licenças. Não há serviço de cobrança ou emissão comercial implantado nesta entrega.

Validação isolada: `cargo test --locked --manifest-path tools/commercial-policy/Cargo.toml` e Clippy estrito. Os testes assinam respostas somente com uma chave de fixture e cobrem o preço único, ausência de limites não solicitados, recusa de redistribuição, estados/grace, vínculos, recursos, limites opcionais e revogação/replay/corrupção pela CLI real.
