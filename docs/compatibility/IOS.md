# Aceitação com o dispositivo iOS do operador

O operador informou possuir um dispositivo iOS. **Entrada no mundo ainda NOT VERIFIED.** O operador informou aplicativo 0.15.10 e forneceu captura da tentativa Windows/Docker: request RakNet 8 recebia resposta de incompatibilidade anunciando 6. A correção aceita 6/8; versão/renderização do aplicativo não foram verificadas de forma independente. Veja docs/protocol/MCPE_0_15_10.md.

O servidor precisa estar em um host alcançável por UDP pelo iOS. Preview HTTP do ambiente cloud não encaminha RakNet/UDP; não use URL de preview como endereço do jogo. Para o primeiro teste, use host Linux/Docker e iOS na mesma LAN, anotando a versão do iOS e do cliente. Não é necessário fornecer identificadores do aparelho/conta.

```bash
# No host LAN com checkout do commit que será testado:
docker build -f deploy/docker/Dockerfile -t aetheris-enterprise:ios .
docker run --name aetheris-ios --rm -p 19132:19132/udp \
  --memory=512m --cpus=2 aetheris-enterprise:ios
```

No Minecraft PE, adicione o IP LAN numérico do **host Docker** e porta 19132. Não use IP interno do container. Registre a versão exibida no jogo, descoberta, login, mundo renderizado, posição/spawn, inventário e blocos. Teste chat, `/ola`, movimento/salto/agachamento, quebra/colocação, reconexão e persistência após shutdown limpo. Use volume/configuração de teste para a etapa de reinício: container `--rm` sem volume não conserva mundo. Nunca substitua automaticamente trusted por self_signed para passar.

Para captura por relay, use execução nativa/host network no Linux ou host sem Docker, seguindo [ORIGINAL_CLIENT.md](ORIGINAL_CLIENT.md): servidor em 127.0.0.1:19132, relay no IP LAN:19132, mesma porta e endereços diferentes. Capture primeiro conexão direta, depois relay; isole diferenças de NAT/porta. A ferramenta não registra JWT/skin/chat/IP.

A evidência deve guardar commit/hash do binário ou ID da imagem, configuração sem segredos, data/duração, versão 0.15.10/iOS, observações visuais e relatório sanitizado. Oculte identificadores em imagens. Um handshake/PlayStatus enviado ou uma declaração no JSON não aprova entrada visual no mundo. A revisão dessa evidência é o próximo passo externo; compatibilidade permanece NOT VERIFIED até sua execução.
