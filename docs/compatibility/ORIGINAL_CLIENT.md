# Aceitação com o cliente original MCPE 0.15.10

Estado: **PARTIAL / entrada, colocação e quebra confirmadas pelo operador no iPhone em 15/10/2026**. [Registro manual](IOS_FIRST_PLAYABLE.md). Não há controle remoto do aparelho; versão por inspeção independente e suíte completa continuam NOT VERIFIED. Consulte IOS.md para o roteiro específico. Os smokes Python, assinaturas de teste e consulta ao PHAR histórico não substituem sua execução. Não há APK, chave privada ou captura bruta distribuída pelo projeto.

## Procedimento reproduzível

Use uma instalação original obtida legitimamente, sem modificação de protocolo. Registre versão exibida, plataforma/versão do sistema, origem da instalação e hash do pacote quando disponível; não inclua identificadores do dispositivo/conta. Versão diferente de 0.15.10 é um teste separado.

1. Compile com `bash scripts/check.sh`. Anote commit, hash SHA-256 de `target/release/aetheris-server` e configurações efetivamente utilizadas.
2. Reserve um mundo exclusivo de teste. A configuração normal usa a autoridade pública histórica (`trusted`). Prepare uma cópia de `config/server.toml` no mesmo diretório, ajuste `[world].path`, mantenha HTTP em loopback e execute `bash scripts/start.sh --config config/compatibility.toml --no-console`. Não remova o lock de um servidor vivo.
3. No cliente, adicione o IP do host de teste e porta UDP 19132. Verifique descoberta, entrada no mundo e renderização do terreno. Teste caminhada, salto, agachamento, seleção dos nove blocos, quebra/colocação, chat e `/ola`. Reconecte; reinicie o servidor com shutdown limpo e confirme o bloco salvo. Teste outro jogador para skin/lista/movimento.
4. Registre cada resultado observado no dispositivo, inclusive mensagem de falha e etapa. Imagens precisam ocultar nome/UUID/conta/IP. O relatório manual deve indicar duração, reconexão, persistência e diferenças visuais. Um `PlayStatus::PLAYER_SPAWN` transmitido não comprova mundo exibido.
5. Execute uma segunda conexão através do relay sanitizado abaixo. Compare a conexão direta e a conexão por relay; diferenças de NAT ou porta não podem ser confundidas com falha no codec.

Nunca altere `trusted` automaticamente para conseguir passar o teste. Caso uma instalação offline emita apenas credenciais autoassinadas, repita em uma configuração isolada com `self_signed` e registre esse modo; ele comprova posse da chave, não titularidade Mojang/Xbox. Credencial expirada ou cadeia diferente precisa de diagnóstico explícito. Nenhum resultado confere permissões administrativas ao jogador.

## Captura sem payloads

Na conexão direta, o servidor pode usar `0.0.0.0:19132`. Para o teste com relay, encerre o servidor e reinicie a cópia de configuração com `[network].bind = "127.0.0.1:19132"`; HTTP continua em loopback. O relay precisa vincular **outro endereço na mesma porta**: o IP LAN do host. Substitua `192.168.1.100` pelo endereço numérico dessa interface:

```bash
python3 scripts/compatibility_capture.py capture \
  --listen 192.168.1.100:19132 --server 127.0.0.1:19132 \
  --client-kind original --duration 300 --output /tmp/aetheris-original.jsonl
```

Adicione o IP LAN do relay e porta **19132** no cliente de teste. O relay aceita apenas o primeiro endpoint do cliente durante a execução. Reserve a porta para esse dispositivo; encerre/reinicie o relay para testar outro endpoint. Em firewall/LAN, libere essa porta somente para o teste planejado. Não vincule servidor e relay simultaneamente ao endereço wildcard na mesma porta.

O baseline Aetheris exige que a porta embutida em OpenRequest2/ClientHandshake seja igual à porta bind do servidor. Um teste inicial `19133 → 19132` recebeu Reply1 e falhou antes de Reply2; o relay encaminhou bytes sem alteração. Por isso o procedimento conserva a porta e separa endereços. Em teste local, os defaults são `127.0.0.2:19132 → 127.0.0.1:19132`. A referência histórica também possui essa checagem, com opção `portChecking`; isso não prova tolerância a outras topologias.

O servidor recebe datagramas através de um socket do relay; endereços embutidos nos handshakes continuam os enviados originalmente. Isso altera origem/porta do cliente e acrescenta latência. A ferramenta foi verificada com UDP real e com o cliente sintético; transparência com o cliente original/NAT ainda **NOT VERIFIED**.

Ctrl+C fecha a captura, preservando o footer. Em outra sessão:

```bash
python3 scripts/compatibility_capture.py report /tmp/aetheris-original.jsonl
python3 scripts/compatibility_capture_test.py
python3 scripts/compatibility_relay_smoke.py
```

O JSONL registra direção, tempo relativo, IDs, tamanhos, confiabilidade, duplicatas e estados de fase. Não grava datagramas completos, IP/porta, GUID, UUID, nomes, coordenadas, chave, JWT, skin, chat ou mensagem de desconexão. Login comprimido sequer é aberto. Os bytes necessários a fragmentação/batches existem somente em memória. O arquivo novo é criado com permissão 0600 em POSIX e não sobrescreve um existente. Nenhum token deve ser acrescentado manualmente ao relatório.

Limites da ferramenta: um cliente, 1.000 datagramas/s combinados, 4 mensagens fragmentadas, 128 fragmentos por mensagem, 256 KiB de fragmentos retidos por até 10 segundos, batch descomprimido de 1 MiB e 128 pacotes internos. Histórico em memória de 4.096 sequências por direção. Log de até 100.000 registros/16 MiB, duração até uma hora. Conteúdo não reconhecido é encaminhado intacto ao servidor, mas recebe diagnóstico categórico na captura; receipt modes 5..7/IPv6 não são decodificados. Não é um sniffer de produção nem emulador completo de RakNet. Contadores `rate_dropped`, `forward_errors`, `records_dropped` ou `parser_errors` impedem usar essa captura como prova completa.

O relatório automático permanece `real_client_compatibility = "NOT VERIFIED"`, inclusive quando `--client-kind original` é informado. Essa opção identifica uma declaração do operador; aprovação exige revisão das observações visuais, configuração, versão e evidência de teste. Nenhuma rotina altera `/ready` ou `client_compatibility_verified`.

Validação da ferramenta nesta execução: 11 testes Python aprovados; relay para o executável real percorreu discovery, handshake, login ES384, 25 chunks, spawn, movimento e chat, sem erros do parser e sem conteúdo de chat persistido. Evidência reproduzível em `relay-validation.json`. Essa evidência identifica explicitamente o cliente sintético e o SHA-256 do binário utilizado; não é captura do original.

## Pontos de diagnóstico históricos

Referência: PHAR do commit `65274c89ccbe3708e364b063b8c178c6a2ae452d`, extraído como dados com validação de tamanho/CRC e sem executar PHP. Layouts estudados; implementação Rust independente.

| Ponto | Evidência histórica e verificação necessária |
| --- | --- |
| Transporte | RakNet 6/8 (8 observado no iOS), uint24 LE, IPv4; conferir MTU observado, endereços embutidos, ACK/fragmentação e ordem em rede real |
| Login | Protocolo 84, chain/skin ES384; tempo/chaves/skin da instalação original ainda precisam de teste |
| Estado inicial | StartGame BE fixo de 51 bytes; comparar metadata local/atributos e comportamento visual |
| Permissões de cliente | AdventureSettings tem três BE32; referência usa user/global 2/2, baseline usava 0/0; Aetheris foi corrigido para 2/2 em teste de bytes independente. Não implica permissão de comando do servidor; exige conferência do cliente |
| Ações comuns | PlayerAction 0x20: EID BE64 e action/x/y/z/face BE32; PlayerInput 0x33: dois floats BE + flags byte; Animate 0x27: action byte + EID BE64. Baseline rejeitava esses IDs; codecs e tratamento autoritativo foram implementados/testados nesta continuação, sem aprovação do original |
| Spawn | Chunks columns e PlayStatus 3 precedem entrada visual; confirmar terreno, inventário, skin e salto sem desconexão |
| Mundo | Columns 16×16×128 são formato de rede; `.aech` é armazenamento próprio. Não comprova leitura Anvil/LevelDB |

A entrada/colocação/quebra já foram confirmadas pelo operador; próximos cenários são efeito visual da quebra, saída/reconexão, persistência, chat e multiplayer. Registre cada um separadamente e corrija divergências com testes independentes, sem estender a aceitação manual para funcionalidades não exercitadas.
