# Aceitação com o dispositivo iOS do operador

**Entrada no mundo, colocação e quebra de blocos confirmadas manualmente pelo operador em 15/10/2026.** Veja [IOS_FIRST_PLAYABLE.md](IOS_FIRST_PLAYABLE.md) para escopo e pendências. Não é certificação integral. O operador informou aplicativo 0.15.10 e forneceu captura da tentativa Windows/Docker: request RakNet 8 recebia resposta de incompatibilidade anunciando 6. A correção aceita 6/8; a versão do aplicativo não foi inspecionada independentemente pelo agente. Veja docs/protocol/MCPE_0_15_10.md.

O servidor precisa estar em um host alcançável por UDP pelo iOS. Preview HTTP do ambiente cloud não encaminha RakNet/UDP; não use URL de preview como endereço do jogo. Para o primeiro teste, use host Linux/Docker e iOS na mesma LAN, anotando a versão do iOS e do cliente. Não é necessário fornecer identificadores do aparelho/conta.

## Atualizar a instalação Windows já utilizada pelo operador

PowerShell normal, mantendo `server-ios-active.toml` (incluindo a escolha explícita `self_signed`) e o volume existente. A primeira etapa usa o cache de compilação; mudanças no executável exigem compilação, sem `--no-cache` nem novo download de todas as dependências se o cache estiver disponível.

```powershell
Set-Location "$env:USERPROFILE\aetheris-api"
git pull --ff-only origin main
if ($LASTEXITCODE -ne 0) { throw "Falha ao atualizar o código" }
$serverConfigPath = (Resolve-Path .\server-ios-active.toml -ErrorAction Stop).Path
docker build -f deploy/docker/Dockerfile -t aetheris-enterprise:ios .
if ($LASTEXITCODE -ne 0) { throw "Falha na compilação; mantenha o container atual" }
```

Somente após a compilação terminar com sucesso, na mesma janela:

```powershell
docker stop --timeout 20 aetheris-ios
docker rm aetheris-ios
docker run -d --name aetheris-ios --memory 512m --cpus 2 -p 19132:19132/udp -v aetheris-ios-data:/srv/aetheris/data --mount "type=bind,source=$serverConfigPath,target=/srv/aetheris/config/server.toml,readonly" aetheris-enterprise:ios
docker inspect --format "{{.State.Health.Status}}" aetheris-ios
```

Se retornar `starting`, aguarde cerca de 20 segundos e repita apenas o `docker inspect`. Depois de `healthy`, conecte o iPhone ao IP LAN do Windows na porta 19132. Não apague o volume nem copie o arquivo montado de volta sobre ele mesmo. O teste visual de partículas/som precisa ser feito após esta atualização.

## Exemplo mínimo em outro host Docker

```bash
# No host LAN com checkout do commit que será testado:
docker build -f deploy/docker/Dockerfile -t aetheris-enterprise:ios .
docker run --name aetheris-ios --rm -p 19132:19132/udp \
  --memory=512m --cpus=2 aetheris-enterprise:ios
```

No Minecraft PE, adicione o IP LAN numérico do **host Docker** e porta 19132. Não use IP interno do container. Registre a versão exibida no jogo, descoberta, login, mundo renderizado, posição/spawn, inventário e blocos. Teste chat, `/ola`, movimento/salto/agachamento, quebra/colocação, reconexão e persistência após shutdown limpo. Use volume/configuração de teste para a etapa de reinício: container `--rm` sem volume não conserva mundo. Nunca substitua automaticamente trusted por self_signed para passar.

Para captura por relay, use execução nativa/host network no Linux ou host sem Docker, seguindo [ORIGINAL_CLIENT.md](ORIGINAL_CLIENT.md): servidor em 127.0.0.1:19132, relay no IP LAN:19132, mesma porta e endereços diferentes. Capture primeiro conexão direta, depois relay; isole diferenças de NAT/porta. A ferramenta não registra JWT/skin/chat/IP.

A evidência deve guardar commit/hash do binário ou ID da imagem, configuração sem segredos, data/duração, versão 0.15.10/iOS, observações visuais e relatório sanitizado. Oculte identificadores em imagens. Um handshake/PlayStatus enviado ou uma declaração no JSON não aprova entrada visual no mundo. O relato atual aprova somente entrada/colocação/quebra declaradas; os demais cenários e a compatibilidade integral permanecem NOT VERIFIED. A imagem posterior de rejeição de login na reconexão precisa do erro correspondente no log para determinar a causa.
