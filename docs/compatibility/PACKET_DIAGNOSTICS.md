# Identificar o pacote que precede a desconexão

Depois da correção RakNet e do teste explícito de identidade local, o operador apresentou a mensagem `Pacote de gameplay ainda não suportado nesta versão`. A mensagem cobre ID desconhecido, ação não implementada, flags auxiliares e animação não suportada. Ela não identifica o ID nem comprova entrada no mundo; não se deve ignorar todos os pacotes para eliminar a desconexão.

## Windows e Docker Desktop, sem recompilar o motor

No PowerShell normal, com o container `aetheris-ios` saudável e o Docker Desktop aberto:

```powershell
Set-Location "$env:USERPROFILE\aetheris-api"
git pull --ff-only origin main
docker run --rm --network container:aetheris-ios --cap-add NET_RAW --mount "type=bind,source=$((Get-Location).Path),target=/work,readonly" -w /work python:3.13-slim python -u scripts/packet_diagnostics.py
```

O comando baixa uma imagem auxiliar Python, sem compilar Rust ou instalar pacotes Python. Esperar `Aguardando conexão do iPhone`, tentar conectar uma vez e aguardar a desconexão. A ferramenta termina quando observa Disconnect do servidor ou após 120 segundos. Compartilhar o bloco `last_client_packets` do JSON final e os indicadores de login/spawn.

O observador usa AF_PACKET dentro do namespace de rede do servidor e requer NET_RAW. O checkout é montado somente para leitura. Nenhum payload é persistido: imprime direção, ID, nome fixo do tipo, tamanho e, quando aplicável, código numérico de ação/animação, flags de PlayerInput e indicador booleano de entity ID zero. Não imprime nome, UUID, endereço, coordenadas, token, chat, skin ou texto do Disconnect. O resultado não concede confiança nem altera autenticação/gameplay.

Existem no máximo quatro observadores, cada qual com as cotas do parser sanitizado existente; o histórico final retém 32 pacotes de aplicação do cliente e a saída incremental é limitada a 64 registros. Chunks do servidor são contados, sem inundar o terminal com cada coluna. Os indicadores de PlayStatus são observações de tráfego, não aprovação visual do cliente original. A inspeção ocorre antes da ordenação do motor; a causa exata deve ser confirmada com o ID/layout/estado correspondente, não apenas pela posição final de um pacote no histórico.

## Verificação realizada

- Seis testes novos: ID desconhecido, direção, Disconnect, PlayStatus sem aprovação automática, fragmentação de login sem exposição, cotas, entradas inválidas e campos auxiliares sem coordenadas.
- Nove testes de diagnóstico de login e onze testes do coletor/relay existentes continuam passando.
- Captura AF_PACKET real, em Python 3.13/Docker com namespace compartilhado/NET_RAW: request de aplicação 0x04 de fixture, Disconnect de retorno e conteúdo privado ausente da saída. Interface loopback de um namespace de teste; não representa um cliente Minecraft.
- Relay sintético completo do servidor validado novamente, sem alterar o binário do motor.
- Windows/iPhone, ID que causa a rejeição atual e entrada visual no mundo: NOT VERIFIED até receber a captura do operador.

## Correção da captura de saída em Ethernet

O teste inicial de AF_PACKET usava loopback. Um teste posterior com dois peers em bridge Docker/eth0 reproduziu uma limitação do filtro ETH_P_IP: o ID de entrada era registrado, mas o Disconnect de saída não era observado. O socket agora usa ETH_P_ALL e o parser continua descartando tudo que não for IPv4/UDP da porta configurada. O mesmo teste passou a observar os dois sentidos sem expor conteúdo privado. A ferramenta pode, portanto, encerrar ao receber o Disconnect e registrar PlayStatus do servidor nessa interface.

Regressão reproduzível, com Docker disponível: `python3 scripts/packet_diagnostics_docker_smoke.py`. Cria uma bridge e containers de fixture com nomes aleatórios, testa entrada/saída e limpa somente esses recursos. Não representa cliente original nem teste visual do mundo.
