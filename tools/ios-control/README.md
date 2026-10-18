# Painel iOS para testes do Aetheris

Prévia em código-fonte para um botão flutuante **AE** dentro do cliente, com **Iniciar, Parar, Reiniciar, Consultar estado, Configurar conexão, Pastas e arquivos, Chat e console**. A dylib usa UIKit e HTTPS; não depende de offsets, hooks ou símbolos internos do Minecraft. O servidor roda em um **PC/VPS**, separado do iPhone.

Alvo informado: **iOS 26, ESign, MCPE 0.15.10**. O Makefile seleciona **arm64**. Confira se o executável da sua IPA contém arm64: uma IPA exclusivamente armv7/32 bits não funciona no iOS 26. Injetar a biblioteca não converte a arquitetura do jogo.

**Estado desta entrega:** agente testado em Linux, incluindo um servidor Aetheris nativo real. O log do GitHub Actions compartilhado pelo operador confirma que a compilação Apple gerou uma dylib Mach-O 64 bits; a etapa seguinte falhou pela ordem dos argumentos de `lipo`, corrigida nesta revisão. O download do artefato ainda depende de uma nova execução completa bem-sucedida. O painel **não foi assinado, injetado nem homologado em iPhone/ESign**. Este ambiente Linux não contém Xcode/SDK Apple; o workflow abaixo usa um runner macOS do GitHub. A injeção/assinatura fica no ESign do operador.

```text
MCPE + AetherisPanel.dylib no iPhone
           │ HTTPS + token + SHA-256 do certificado
           ▼
agent.py no PC/VPS, sempre ativo
           │ inicia um comando local fixo; envia stop ao stdin
           ▼
aetheris-server nativo + mundo de teste
```

## 1. Preparar o PC/VPS

Requisitos: Python **3.10+**, OpenSSL para gerar o certificado de teste e um **binário nativo desta revisão** Aetheris (`cargo build --locked --release -p aetheris-server`). O agente não tem dependências pip. O agente desta prévia **não controla Docker, systemd ou um servidor que já esteja executando por outro supervisor**. Para esse teste use uma instância nativa e um mundo de teste separado; não execute dois supervisores sobre o mesmo mundo/portas.

Ao usar o ZIP, coloque a pasta `ios-control` extraída dentro de `tools/` no checkout do Aetheris. O ZIP inclui `server-console-chat.patch`, com as alterações Rust sobre a base publicada `583589e`. Se estiver usando essa base limpa, aplique com `git apply /caminho/ios-control/server-console-chat.patch` na raiz do Aetheris antes de compilar. Não reaplique o patch em um checkout que já contém estas alterações. O pacote não inclui binários do servidor nem SDK Apple.

No diretório do repositório, em macOS/Linux:

```bash
mkdir -p tools/ios-control/local
cp tools/ios-control/agent.example.json tools/ios-control/local/control.json
python3 -c 'import pathlib,secrets; p=pathlib.Path("tools/ios-control/local/control.token"); p.write_text(secrets.token_hex(32)); p.chmod(0o600)'
openssl req -x509 -newkey rsa:2048 -sha256 -nodes -days 30 \
  -subj "/CN=Aetheris test control" \
  -addext "subjectAltName=IP:192.168.1.20" \
  -addext "extendedKeyUsage=serverAuth" \
  -keyout tools/ios-control/local/control.key \
  -out tools/ios-control/local/control.crt
chmod 600 tools/ios-control/local/control.key
```

Substitua **192.168.1.20** pelo IP LAN do PC antes de gerar o certificado. Para VPS com DNS e certificado de uma CA confiável, use esse certificado/chave, configurando o hostname correspondente no painel. `certificate` pode ser uma cadeia PEM com o certificado do servidor primeiro. A impressão digital sempre se refere a esse primeiro certificado.

Edite `local/control.json`. Todos os caminhos de arquivo, `folders` e `cwd` são relativos ao **JSON**; o executável e argumentos relativos são resolvidos pelo sistema no **cwd**. No exemplo, `cwd: "../../.."` aponta para a raiz deste repositório, e o comando é `target/release/aetheris-server --config config/server.toml --console-chat`. O processo usa esse console para salvar/desligar; **não inclua `--no-console`**. `--console-chat` é novo nesta revisão e ativa o registro público necessário ao painel; um binário antigo não reconhece a opção.

Para Windows, use Python/OpenSSL locais e caminhos próprios, por exemplo:

```json
{
  "listen": "0.0.0.0",
  "port": 9443,
  "certificate": "control.crt",
  "private_key": "control.key",
  "token_file": "control.token",
  "cwd": "C:/Aetheris",
  "command": ["C:/Aetheris/aetheris-server.exe", "--config", "C:/Aetheris/config/server.toml", "--console-chat"],
  "log": "server.log",
  "stop_timeout": 30,
  "ready_url": "http://127.0.0.1:9090/ready",
  "folders": {
    "worlds": "C:/Aetheris/data",
    "plugins": "C:/Aetheris/plugins",
    "config": "C:/Aetheris/config"
  }
}
```

No TOML do servidor, configure um mundo de teste separado e mantenha `[admin].bind` em loopback. `ready_url` é opcional; precisa apontar para o `/ready` da **mesma instância**, publicado em loopback. Sem esse campo, o painel identifica o processo ativo e informa que não conferiu a prontidão de login. O agente não escolhe um mundo nem habilita plugins automaticamente: você edita essa configuração explicitamente no painel ou no PC.

Obtenha a impressão digital e ligue o agente:

```bash
python3 tools/ios-control/agent.py --fingerprint tools/ios-control/local/control.crt
python3 tools/ios-control/agent.py --config tools/ios-control/local/control.json
```

No Windows, substitua `python3` por `py -3` se necessário. O Aetheris só é iniciado ao tocar **Iniciar**. Mantenha esse terminal aberto. Permita **TCP 9443** do iPhone ao agente e **UDP 19132** ao jogo na rede de teste; não é necessário expor o HTTP administrativo 9090. Use o IP do PC/VPS no painel e no endereço de servidor do Minecraft, cada um com sua porta correspondente.

O agente requer Bearer de 32–256 caracteres e HTTPS/TLS 1.2+. Oferece ciclo de vida, arquivos nas raízes nomeadas e o **console administrativo do Aetheris**, sem shell do sistema operacional. Esse token concede as funções administrativas do painel; não o distribua a jogadores. O token é salvo no Keychain e nunca é devolvido pelo agente; endpoint e impressão digital ficam nas preferências do app. Certificado/chave/token locais e arquivos de build estão ignorados pelo Git. O cliente recusa redirects e verifica a impressão digital em cada conexão.

## 2. Compilar a dylib

### Pelo Windows ou navegador da VPS, sem um Mac próprio

O repositório inclui [Compilar painel iOS](../../.github/workflows/ios-panel.yml), executado manualmente no GitHub Actions:

1. Entre na conta GitHub que tem permissão para executar Actions neste repositório.
2. Abra [a página da compilação](https://github.com/blizzardplugin/aetheris-api/actions/workflows/ios-panel.yml).
3. Clique **Run workflow** (Executar fluxo de trabalho), selecione a branch **main** e confirme **Run workflow**. Isso solicita uma máquina macOS do GitHub; não instala Xcode na VPS/Windows.
4. Abra a execução que aparecer na lista. Quando terminar **com sucesso (verde)**, role até **Artifacts** (Artefatos).
5. Clique **AetherisPanel-arm64** para baixar o ZIP e extraia-o. O arquivo a transferir ao ESign é **AetherisPanel.dylib**. O ZIP também contém `SHA256SUMS` e `BUILD-INFO.txt`, identificando hash, commit e versão do Xcode/SDK usados.
6. Siga a seção de injeção abaixo. Não é necessário fornecer certificado ou senha de assinatura ao GitHub; a assinatura de instalação ocorre no ESign.

O download fica disponível por **7 dias**. O workflow não roda automaticamente em cada commit. Se Actions estiver desativado, habilite-o nas configurações do repositório; se **Run workflow** não aparecer, confira o login, a permissão de escrita/execução e a presença do arquivo na branch padrão. Restrições de conta, organização ou faturamento de runners precisam ser resolvidas no GitHub. Se a execução ficar vermelha, abra a etapa que falhou para ver o erro; não haverá garantia de um artefato válido.

Esse job compila e verifica a arquitetura do arquivo. Não instala a IPA nem testa a interface no iPhone.

Se uma execução antiga falhou com símbolos `_CGPointZero`/`_CGRectGetMaxX`/`_CGRectGetMinY` ausentes, o Makefile foi corrigido para vincular explicitamente **CoreGraphics**. Inicie uma **nova execução com Run workflow na main atualizada**. O botão **Re-run jobs** de uma execução antiga usa o mesmo commit antigo e não recebe essa correção.

### Em um Mac local

Em um Mac com Xcode e iPhoneOS SDK selecionados:

```bash
cd tools/ios-control/panel
make ARCHS=arm64
file build/AetherisPanel.dylib
xcrun lipo -info build/AetherisPanel.dylib
```

Saída esperada: **`panel/build/AetherisPanel.dylib`**, Mach-O dylib arm64, **sem assinatura**. O alvo mínimo do código é iOS 12; isso não exige usar um SDK antigo. O nome de instalação usa `@rpath/AetherisPanel.dylib`. Não utiliza Theos, MobileSubstrate, um tweak loader ou jailbreak. A biblioteca precisa ser adicionada às dependências do executável pela ferramenta de injeção, e a IPA inteira precisa ser assinada de forma compatível com o aparelho.

## 3. Injetar com ESign e conectar

1. Guarde uma cópia da IPA de teste. Confira a arquitetura **arm64** do executável.
2. Transfira `AetherisPanel.dylib` para o ESign. Na operação de assinatura da IPA, use o recurso de adicionar/injetar biblioteca da sua versão do ESign. Selecione a dylib, faça a injeção e assine a biblioteca/aplicativo com a identidade/perfil que você utiliza para instalar no seu aparelho. Apenas copiar a dylib para a pasta do app não a carrega.
3. Para acesso ao PC na rede local, acrescente ao `Info.plist` da IPA a chave string **`NSLocalNetworkUsageDescription`**, por exemplo: `Controlar o servidor Aetheris de teste no meu computador`. Autorize o acesso quando o iOS perguntar.
4. Se estiver usando o certificado autoassinado de teste, crie o perfil de instalação a partir do **certificado público original da VPS**:

   ```bash
   python3 tools/ios-control/ios_profile.py \
     --certificate tools/ios-control/local/control.crt \
     --output tools/ios-control/local/control.mobileconfig
   ```

   O helper valida o X.509 com OpenSSL, verifica CA/expiração e incorpora os mesmos bytes DER num perfil Apple contendo **somente o certificado público**. O SHA-256 exibido deve coincidir com o `--fingerprint` do agente. Não altera certificado, chave, token ou servidor. Se o destino já existir, preserva-o: escolha outro nome para gerar uma nova cópia.

   Transfira **`control.mobileconfig`** ao iPhone por um canal confiável como seu iCloud Drive. Abra-o, confira o nome **Aetheris Control — teste** e que o conteúdo é apenas um certificado; instale em **Ajustes → Geral → VPN e Gerenciamento de Dispositivo**. Depois habilite a confiança em **Geral → Sobre → Ajustes de Confiança de Certificado**. O perfil é removível e não configura VPN, DNS nem gestão remota. Esta instalação ainda precisa ser confirmada no aparelho.

   Se for necessário copiar manualmente pelo Web Console, exiba `cat tools/ios-control/local/control.mobileconfig`, copie o XML completo desde `<?xml` até `</plist>` para o Bloco de Notas e salve como **control.mobileconfig**, tipo **Todos os arquivos**, codificação **UTF-8**. Não copie prompts do terminal nem substitua o conteúdo por um exemplo. Só renomear `.crt` para `.mobileconfig` não converte o formato. “Perfil inválido” também pode indicar conteúdo incompleto, extensão errada ou corrupção da cópia; o helper deve usar o certificado original na VPS, não essa cópia.

   Não transfira `control.key` ou `control.token` como arquivos de perfil. Use IP/hostname presente no SAN do certificado. Mantenha as proteções ATS do aplicativo; o painel também exige a impressão digital exata e recusa redirects.
5. Abra o jogo. Toque no botão **AE**; ele pode ser arrastado. Em **Configurar conexão**, preencha `https://IP_DO_PC:9443`, o conteúdo do seu `control.token` e o SHA-256 exibido por `--fingerprint` (64 caracteres hexadecimais). O SHA-256 não é o hash do arquivo PEM.
6. Toque **Iniciar** e depois **Consultar estado** até aparecer **Pronto para login**. No próprio Minecraft, adicione/entre no servidor `IP_DO_PC`, porta UDP `19132` ou a porta que você configurou. O painel não automatiza a conexão do cliente ao mundo.

O painel não modifica a simulação do cliente. Parar/reiniciar o servidor desconecta os jogadores normalmente. Uma falha de rede depois de tocar em um botão deixa o resultado desconhecido: consulte o estado antes de tentar de novo. Quando o certificado for renovado, atualize a impressão digital no painel.

## 4. Pastas, mundos e plugins

`folders` configura até **12 pastas nomeadas** no PC/VPS. Elas devem ser distintas, sem sobreposição, e não podem conter o agente JSON/lock, certificado/chave/token, log ou executável. Você pode acrescentar, por exemplo, `fixtures` ou `resources`, com caminhos próprios; os caminhos absolutos não são apresentados ao telefone. Alterar as raízes exige editar o JSON no PC e reiniciar o agente. As mesmas pastas continuam editáveis diretamente pelo computador.

No painel, abra **Pastas e arquivos**:

- Navegue pelas raízes e subpastas; cada listagem mostra até 256 entradas.
- Toque **+** para criar pasta, enviar um arquivo do app **Arquivos** ou importar um ZIP em **uma pasta nova**. Até **32 MiB** por arquivo/ZIP; ZIP com até **2048 entradas e 128 MiB descompactados**. Não há extração sobre um mundo/plugin existente. O conteúdo é preparado em área temporária e publicado depois da validação.
- Toque em um arquivo para baixar, editar texto UTF-8 de até **256 KiB**, renomear ou remover. Arraste uma linha para a esquerda para opções de pasta: renomear ou remover **somente se vazia**. Não há exclusão recursiva pelo HTTP.
- **Enviar** cria um arquivo novo e recusa substituir um nome existente. **Editar texto/Salvar** usa o SHA-256 lido para detectar alterações feitas entre a leitura e o salvamento. As solicitações do agente são serializadas; editores externos no PC não compartilham esse bloqueio, então evite gravar simultaneamente o mesmo arquivo pelas duas interfaces.
- Todas as **mutações de arquivos exigem servidor parado**. Listagem e download são permitidos enquanto ele roda; pare-o também para obter uma cópia consistente dos arquivos de mundo. Links simbólicos/hardlinks, reparse points Windows, caminhos absolutos, `..`, nomes reservados e entradas ZIP inseguras são recusados.

Mundos importados precisam do formato aceito pelo Aetheris; copiar uma pasta não converte PocketMine/Anvil/LevelDB. Use a [migração de mundos](../../docs/world/MIGRATION.md) quando necessário. Para trocar o mundo principal, pare o servidor, edite `[world].path` no TOML e inicie novamente. O caminho do mundo é relativo ao TOML; por exemplo, `path = "../data/meu-teste"` para `config/server.toml`. O editor não valida nem reescreve TOML automaticamente: um erro aparece na saída local/status do processo.

Enviar arquivos de plugin também **não os ativa automaticamente**. Configure os pares `manifest`/`module` em `[[plugins]]` (WASM) ou `[[lua_plugins]]` (Lua) no TOML, com os caminhos relativos ao TOML, e inicie/recarregue conforme o contrato. PHP exige o conversor/portabilidade existente, não é executado diretamente por esse painel. Consulte [SDK/API](../../docs/plugin-api/CONTROLLED_WRITES_AND_RELOAD.md). Não copie binários/worlds incompatíveis para substituir uma instância em uso.

## 5. Chat público e console

Em **Chat e console**, escolha **Chat público** para conversar com jogadores via comando `say` e ver as mensagens públicas aceitas. **Console** mostra esse fluxo e o retorno dos comandos administrativos: `status`, `list`, `plugins`, `reload plugins` etc. Escreva um comando por envio; não é um terminal do PC. O agente rejeita caracteres de controle/novas linhas, limita a fila a 32 comandos, mantém uma vaga de desligamento e admite no máximo um envio a cada 100 ms. Limite: **251 bytes UTF-8** para mensagem pública, **255** para comando completo.

O Aetheris só registra mensagens de jogadores quando iniciado explicitamente com **`--console-chat`**, desligado por padrão. O registro é feito **após os vetos dos eventos nativos/WASM**; mensagens canceladas, comandos dos jogadores e mensagens privadas não entram no fluxo público. `say`/`me` aceitos também são registrados. Mantenha `RUST_LOG=info` (ou os targets `aetheris_chat` e `aetheris_server` em `info`) para receber chat e respostas. O formato JSON dos resultados do console passa a usar o campo sem ambiguidade `command_message`, preservando `message="command_result"`.

Enviar devolve **enfileirado**, sem afirmar que o comando foi executado. A confirmação vem no retorno do servidor; erros aparecem no console. O painel consulta a cada 2 segundos enquanto a tela está aberta, mantém até 500 registros na interface e recebe até 128 registros/64 KiB de leitura por consulta. Não é transmissão em tempo real garantida nem arquivo de auditoria: o logger existente tem fila limitada e pode perder registros sob saturação. Não há retransmissão automática de comandos após falha de rede.

O fluxo usa o log local append `server.log` e transmite **somente registros de chat e resultado/erro de console**, sem disponibilizar o log bruto inteiro. O arquivo continua no PC/VPS e não tem rotação automática; não edite/rotacione enquanto o painel estiver lendo. Após truncar manualmente, reabra o painel para reiniciar o cursor. Mensagens públicas ficam nesse arquivo quando o recurso está ativo.

### Diagnosticar a conexão do painel

Um servidor aparecendo online no Minecraft confirma uma resposta UDP; não confirma acesso ao agente HTTPS na porta TCP 9443. No Safari do mesmo iPhone, abra `https://IP_DO_AGENTE:9443/v1/status`, sem token na URL. Se aparecer `{"error":"unauthorized"}`, o agente respondeu e é possível conferir em seguida o endereço salvo, o token e a impressão digital do painel. Esse teste não valida o token nem o pin da dylib. Se o Safari não conectar, confira processo/porta/firewall. Se reclamar do certificado, confira IP/SAN, validade e confiança no certificado correto, sem ignorar o erro de TLS.

As novas compilações do painel mostram o código de erro de rede e distinguem explicitamente SHA-256 incorreto de falha TCP/TLS. Não exibem URLs, tokens ou `NSError.userInfo`. A alteração requer gerar e instalar uma nova dylib; o diagnóstico nativo ainda deve ser confirmado no iPhone.

Token e impressão digital podem ter o mesmo tamanho; identifique-os pela origem: `control.token` é a credencial administrativa, enquanto `agent.py --fingerprint control.crt` calcula o SHA-256 público do certificado. Não os troque. Se um token foi compartilhado, pare o agente pelo seu terminal com Ctrl+C (isso também pede parada limpa do filho), aguarde seu encerramento e gere outro:

```bash
umask 077
openssl rand -hex 32 > tools/ios-control/local/control.token
RUST_LOG=info python3 tools/ios-control/agent.py --config tools/ios-control/local/control.json
```

Atualize apenas o campo Token no painel. O agente lê o token na inicialização: mudar somente o arquivo com um agente antigo ainda aberto não revoga o valor em memória. Certificado e SHA-256 permanecem iguais nessa troca. Não é necessário recompilar o servidor.

### Rotas do agente

Todas exigem o mesmo Bearer e TLS. Apenas as rotas especificadas recebem corpo.

| Método/caminho | Função |
| --- | --- |
| `GET /v1/status` | Estado do processo e `/ready` opcional |
| `POST /v1/start`, `/v1/stop`, `/v1/restart` | Ciclo de vida; corpo vazio |
| `GET /v1/folders` | Nomes das raízes e cotas |
| `GET /v1/files?root=...&path=...` | Listagem |
| `GET /v1/file?root=...&path=...` | Bytes e SHA-256 no ETag |
| `PUT /v1/file?root=...&path=...` | Bytes, até 32 MiB; `If-Match` para substituir versão conhecida |
| `PUT /v1/archive?root=...&path=...` | ZIP para pasta nova |
| `POST /v1/files/mkdir`, `/rename`, `/remove` | JSON com `root`, `path`; `destination` no rename; `sha256` para remover arquivo |
| `GET /v1/console?offset=...` | Registros e próximo cursor de bytes |
| `POST /v1/chat` | JSON `{"message":"Olá"}` |
| `POST /v1/console` | JSON `{"line":"status"}` |

## Desligamento e recuperação

**Parar** envia `stop` e aguarda até `stop_timeout` segundos. **Reiniciar** só inicia outro processo depois que o anterior saiu. Se o prazo acabar, retorna erro e **preserva o processo**, sem kill forçado. Confirme o log local `server.log` antes de agir sobre esse processo. Se o processo já estiver ativo, **Iniciar** devolve seu estado, sem duplicá-lo.

Ctrl+C/SIGTERM no agente também solicita o desligamento do filho. O arquivo `control.lock` impede dois agentes para o mesmo JSON; fica preservado se houver crash ou um filho que não parou. Confira e encerre o processo antigo antes de remover manualmente esse arquivo. Não use outra cópia do JSON para contornar essa proteção. Se o agente cair e deixar um filho, o agente reiniciado não adota processos existentes.

O agente não oferece pareamento multiusuário, gestão de contêineres ou controle de instalações de terceiros. As sessões do console e as alterações de pastas não têm permissões separadas: o token representa o operador desse servidor de teste.

## Validação reproduzível

```bash
python3 tools/ios-control/tests.py
# Linux/macOS, com as dependências de scripts/requirements-test.txt:
python3 tools/ios-control/smoke.py --binary target/release/aetheris-server
```

Em 18/10/2026: **21 testes passaram**, cobrindo TLS/Bearer, rotas, recusa de origem de navegador, ciclo de vida, fila de console, cursor, bloqueio de escrita online, comparação SHA-256, caminhos, links e ZIPs. O smoke HTTPS passou com o servidor nativo desta revisão e um **cliente sintético MCPE protocolo 84**: upload/download/edição, importação ZIP, recusa de escrita online, entrada no mundo, chat nos dois sentidos, retorno de `status`, mensagem cancelada ausente do log, start/stop/restart e encerramento do filho. `cargo fmt`, Clippy estrito dos dois crates alterados, build release, dois testes Rust existentes de veto de chat e `scripts/mcpe_smoke.py` também passaram.

O pacote traz `VALIDATION.json` com hashes das fontes e do binário usado. Nenhum teste Linux comprova compilação Objective-C, assinatura/injeção no ESign, apresentação do painel, acesso ao app Arquivos ou conexão TLS no iOS 26. Esses passos continuam dependendo de build Apple e teste no aparelho.

Após acrescentar o gerador de perfis, a suíte Python passou com **24 testes**. Os três novos verificam o conteúdo DER e SHA-256 preservados no perfil/CLI, recusa de certificado corrompido/chave privada e proteção de arquivos existentes. Isso valida a geração do `.mobileconfig`, não sua instalação ou confiança no iOS.
