# Homologação nas interfaces dos painéis

Esta verificação complementa os testes dos adaptadores de [PANELS.md](PANELS.md). O resultado atual está em [panel-ui-readiness.json](../validation/panel-ui-readiness.json), com capturas, transcrições e resultado por ciclo em [panel-ui/](../validation/panel-ui/). Instalar o painel e abrir sua tela de login não comprova a execução de uma instância Aetheris.

## Multicraft: aprovado no laboratório Linux

Foi usado o pacote oficial Multicraft 2.5.0, daemon build 913188 e painel 2.5.0-64, em modo gratuito, com uma instância e dez slots. O frontend executou com PHP 8.2.34/PDO SQLite em Debian 12. O diretório `protected` ficou bloqueado pelo servidor HTTP e o instalador foi desativado após a configuração.

O teste usou Chromium/Playwright contra o frontend PHP real, o daemon proprietário e o executável Linux do pacote `0.1.0-local.f354169`. Não substituiu chamadas do daemon por mocks. O launcher foi selecionado no campo JAR File por um link externo ao pacote, conforme o guia de instalação.

| Verificação pela interface | Resultado exigido e observado |
| --- | --- |
| Start | Processo nativo iniciado pelo daemon; `/ready` responde 200; interface mostra Online |
| Console | Comando `help` recebe resposta correspondente; `save-all` registra `save_all_complete` |
| Jogadores | Cliente de teste com login UDP assinado entra no mundo; `list` alimenta ClienteBR e 1/10 jogadores na interface |
| Stop | Encerramento ordenado, endpoint deixa de responder e interface mostra Offline |
| Reinício | Inventário de sete diamantes, configuração e arquivo de plugin do operador permanecem |
| Atualização | Seleção de outro launcher pela interface instala a versão em diretório próprio e mantém os dados |
| Rollback | Seleção do launcher anterior pela interface recupera a versão anterior e mantém os dados |

Os quatro ciclos completos passaram: inicial, reinício, atualização e rollback. A fixture de atualização altera a versão do manifesto e reutiliza os mesmos bytes do executável. Ela comprova a seleção pelo painel e a preservação dos dados; compatibilidade entre esquemas diferentes de mundo exige um teste específico com as respectivas versões e backups.

O teste também verificou que não restou `pending.aetx` após as paradas. A listagem de jogadores é consumida pelo parser do Multicraft e aparece na contagem/lista da interface; não é obrigatório que a linha bruta de `list` apareça no console. A automação aguarda a resposta AJAX de cada comando antes de enviar o próximo ou recarregar a página.

A homologação cobre essa versão do Multicraft e esse caminho nativo Linux. Não comprova Windows, configuração de NAT/firewall de provedores, clientes MCPE originais ou isolamento de múltiplos clientes em produção.

## AMP: instalação real e requisito de licença

O pacote oficial AMP 2.8.0.8 e o Instance Manager da mesma versão foram instalados no laboratório. O login administrativo, o assistente inicial, o dashboard ADS e a seleção do template Aetheris foram exercitados pelo navegador. A própria tela de licença informa que é possível terminar a configuração básica sem chave, mas que a ativação é necessária para criar instâncias e usar os recursos licenciados. A [captura dessa tela](../validation/panel-ui/amp-licence-required.png) e sua [transcrição](../validation/panel-ui/amp-licence-required.txt) registram o requisito.

A importação real revelou duas lacunas do guia/template: era preciso cadastrar `LOCAL/Aetheris:main` como origem e fornecer o campo obrigatório `Meta.DisplayImageSource`. Sem o campo, o ADS registrava `missing required keys: GenericModule.Meta.DisplayImageSource` e ignorava a aplicação. O template foi corrigido, ganhou uma regressão no teste de contrato e apareceu na lista oficial; a [captura da seleção](../validation/panel-ui/amp-aetheris-template.png) registra o resultado.

O conjunto corrigido está também em `dist/aetheris-panel-homologation/aetheris-amp-2.8.0.8-reviewed.zip`, com checksum separado. Ele contém os seis arquivos na raiz, prontos para extração na pasta local de templates. Para usar um pacote de servidor gerado antes desta correção, importe esse conjunto externo: não altere o pacote imutável indicado por `PackagePath`. Os binários e a imagem offline anteriores não foram modificados por esta rodada.

Não foi fornecida uma licença AMP para o laboratório. A execução do Aetheris pelo módulo Generic permanece pendente de ativação válida; a instalação do ADS não é homologação do ciclo de vida do Aetheris. Os testes anteriores do contrato do adaptador continuam válidos dentro do escopo registrado em [hosting-release.json](../validation/hosting-release.json).

A tentativa pelo botão Create Instance, com Aetheris selecionado e After Creation em Do Nothing, foi recusada pelo próprio AMP: `An AMP licence key must be specified in settings to create new instances. See Configuration > Instance Deployment > Deployment Defaults > Licence Key.` A [captura da recusa](../validation/panel-ui/amp-creation-result.png) e a [transcrição](../validation/panel-ui/amp-creation-result.txt) identificam o bloqueio externo. Não houve compra nem ativação de licença.

Para concluir, ative uma licença válida por meio seguro, sem colocar chaves no Git, em relatórios ou no chat. Reexecute o assistente de configuração se necessário. Instale os arquivos de `deploy/amp/` juntos em `Plugins/ADSModule/DeploymentTemplates/LOCAL-Aetheris-main`; adicione `LOCAL/Aetheris:main` a Configuration Repositories em Configuration → Instance Deployment → Instance Management, clique em Fetch Latest e recarregue o dashboard.

Crie uma instância Aetheris dedicada, configure `PackagePath`, `ReleaseVersion` e portas exclusivas, execute Update e repita os casos da tabela usando os botões do AMP. Registre também uma tentativa de Update com pacote adulterado ou versão divergente: deve falhar sem substituir a versão instalada ou os dados do operador. Faça a restauração da cópia de teste antes de prosseguir. Atualização e rollback entre versões com esquemas distintos exigem backups compatíveis.

Somente após esses casos passarem, com versão do produto, hashes, logs e capturas correspondentes, o resultado de execução no AMP pode mudar para PASS. Não modifique o painel para contornar a ativação.

## Laboratório e evidência

Os downloads vieram por HTTPS dos fornecedores, com TLS verificado. O relatório registra os hashes dos arquivos efetivamente utilizados. No proxy da nuvem, foi necessário habilitar os domínios oficiais e instalar no container a CA pública já fornecida pelo ambiente; a verificação TLS permaneceu ativa.

O laboratório está isolado em `/tmp/aetheris-panel-lab`, no container local `aetheris-panel-homologation`. Ele usa diretórios e portas de teste e não contém mundos de clientes. Credenciais de teste, cookies, chaves de autenticação e bancos internos dos painéis permanecem fora do repositório; os binários proprietários dos fornecedores não são redistribuídos nos pacotes Aetheris.

A automação exata do Multicraft está em [multicraft-ui-smoke.py](../validation/panel-ui/multicraft-ui-smoke.py); depende do laboratório, da sessão autenticada e da chave gerada para a fixture. Ela altera apenas a instância de laboratório e não deve ser apontada para um servidor de cliente. As transcrições e capturas permitem revisar o resultado sem acessar essas credenciais.

Nenhuma publicação em Git, GitHub Releases ou registro de imagens faz parte desta homologação.
