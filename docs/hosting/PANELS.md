# Multicraft e AMP

Os adaptadores usam STDIN/STDOUT, `stop` gracioso, a prontidão JSON `ready_for_login=true` e portas por instância. Não implementam RCON Java nem tratam uma porta aberta como servidor pronto. Configuração do jogo, autenticação e plugins continuam em `config/server.toml`/`config/aetheris.yml`; o painel não reescreve esses arquivos.

Pré-requisitos: pacote [verificado](RELEASES.md), Python 3.11+ para a instalação, Linux x86_64 com glibc 2.36+ ou Windows x86_64 para o AMP. Lua tem isolamento seccomp em Linux e AppContainer/Job Object em Windows x86_64; a execução nativa Windows requer validação no runner próprio. A licença do painel é fornecida pelo operador; nenhum painel proprietário é incluído no pacote.

## Multicraft — Linux

1. Extraia o pacote verificado num diretório versionado de leitura do daemon, por exemplo `/opt/multicraft/jar/aetheris-VERSAO/`. Não extraia sobre o diretório de um cliente.
2. Crie um link fora do pacote, por exemplo `jar/aetheris-VERSAO.py` apontando para `aetheris-VERSAO/aetheris.py`, e copie `integrations/aetheris.conf` para `jar/aetheris-VERSAO.py.conf`. Personalize somente essa cópia externa do perfil; o pacote verificado permanece imutável. No Multicraft, selecione esse script como arquivo de servidor personalizado, com caminho completo e configuração `.conf` correspondente. Recarregue as configurações do daemon pelo mecanismo da instalação.
3. Ajuste `/usr/bin/python3` no campo `[start] command` se necessário. O daemon executa o comando no diretório da instância; `{JAR}`, `{IP}` e `{PORT}` são substituídos pelo Multicraft. O script não usa Java ou `MAX_MEMORY`; limites de memória/CPU pertencem ao processo/painel.
4. Reserve `{PORT}`/UDP para o cliente e `{PORT}+1`/TCP em loopback para administração. Para UDP 65535 ou outra reserva, acrescente `--admin-port PORTA` ao comando. Bind externo/NAT deve usar a mesma porta do cliente.
5. Inicie a instância. O launcher verifica o pacote, instala `versions/VERSAO`, semeia apenas arquivos ausentes e faz `exec` do servidor. PID, console e sinais passam ao executável nativo. `list`, `say`, `save-all` e `stop` são comandos reais; a contagem usa a resposta de `list`. O daemon faz heartbeat por console, não por ping Java.

Atualizar/voltar de versão: pare e faça backup integral; selecione o `aetheris.py` do pacote desejado e reinicie. A configuração original e os dados permanecem no diretório da instância. A versão antiga dos dados pode precisar ser restaurada para um binário antigo. Não use downloads automáticos não autenticados: `source`/`configSource` ficam vazios.

## AMP — módulo Generic

O conjunto completo está em `deploy/amp/` e em `integrations/amp/` do pacote. Os arquivos ficam **juntos, sem subpastas**, num repositório de templates local: no diretório ADS `Plugins/ADSModule/DeploymentTemplates`, crie `LOCAL-Aetheris-main` e copie os arquivos. Em Configuration → Instance Deployment → Instance Management, adicione `LOCAL/Aetheris:main` a Configuration Repositories e clique em Fetch Latest. Aguarde a atualização e recarregue o dashboard: Create Instance deve listar `Aetheris / Aetheris Enterprise MCPE 0.15.10`. O cadastro da origem local é necessário para o ADS carregar o manifesto. `Meta.DisplayImageSource` também é obrigatório no AMP 2.8.0.8; sua ausência faz o painel ignorar o template. Não cadastre a raiz deste repositório como repositório remoto de templates: os templates estão numa subpasta, não na raiz.

Configure:

| Campo | Uso |
| --- | --- |
| `PackagePath` | Caminho absoluto do pacote extraído e verificado, legível pelo usuário do AMP |
| `ReleaseVersion` | Valor exato de `release.json`, como `0.1.0-local.f354169` |
| `GamePort` | Porta UDP alocada; coincide com a porta externa |
| `HealthPort` | Porta TCP de loopback exclusiva por instância |

Clique em Update com a instância parada. A etapa `Executable` executa `release_installer.py install --require-version ...` usando `python3` no Linux/`python` no Windows. Não injeta credenciais nem baixa arquivos privados por URL pública. Falha de integridade ou versão impede a atualização. O executável configurado é `versions/{{ReleaseVersion}}/aetheris-server[.exe]`, com `--config config/server.toml`, diretamente pelo AMP. O `stop` usa STDIN e timeout de 30 s. Readiness exige a linha JSON; a contagem de jogadores usa o console `list` e o HTTP do servidor, sem inventar eventos de join que não existem no log.

As portas são aplicadas por variáveis nativas de runtime, sem editar o TOML. Outras configurações são acessíveis pelo gerenciador de arquivos do painel. Não há editor TOML disfarçado de INI. A imagem standalone Docker não é `ampbase`; este template usa execução nativa. Instâncias em containers geridos pelo AMP requerem uma imagem ampbase própria e homologação separada.

Atualizar: pare, faça backup, prepare/verifique o pacote novo, altere `PackagePath` e `ReleaseVersion`, execute Update e inicie. Retornar à versão anterior usa os valores anteriores e, quando necessário, restauração do backup compatível. Cada versão é imutável; não reutilize o mesmo número para outros binários.

## Evidência e referência

`python3 scripts/hosting_release_smoke.py --package PACOTE` exercita as substituições dos templates com executáveis reais: readiness, console, login/UDP, parada, reinício e preservação. A [homologação pelas interfaces reais](PANEL_HOMOLOGATION.md) complementa esse contrato: Multicraft 2.5.0/Linux passou pelos quatro ciclos, console, contagem de jogadores e preservação dos dados. AMP 2.8.0.8 teve instalação, login e seleção do template verificados; o ciclo de vida da instância Aetheris permanece **NOT VERIFIED**, pendente de licença válida. Windows é preparado pela CI e tem sua verificação própria; um build Linux não é prova de execução Windows.

Referências pesquisadas: [AMP Generic](https://github.com/CubeCoders/AMP/wiki/Configuring-the-'Generic'-AMP-module), [templates oficiais AMP](https://github.com/CubeCoders/AMPTemplates), [ClearSky Multicraft](https://github.com/ClearSkyTeam/MulticraftConfig) e [coleção Multicraft](https://github.com/ValentinTh/MultiCraft-JAR-Conf). Usados para fatos de formato, sem copiar suas implementações. Os sites oficiais do Multicraft estavam inacessíveis nesta máquina; os testes registram o alcance dessa evidência.
