# Ciclo climático — MCPE 0.15.10 / protocolo 84

Implementação Rust independente, continuando a agricultura local sobre `d278216`. Entrega local, sem commit/push. Não exige plugin adicional nem altera os arquivos do checkout original.

## Funcionamento

Cada mundo/Realm mantém seu estado e os ticks restantes dentro do snapshot dinâmico existente. O ciclo automático inicia limpo, espera de 300 a 900 segundos ativos e escolhe chuva (80%) ou tempestade com chuva (20%). Após um período chuvoso/trovejante retorna ao limpo. As durações são sorteadas novamente a cada transição, inclusive quando mínimo e máximo são iguais. Trovões secos são disponíveis por comando/API, sem sorteio automático padrão.

O tempo usa passos de simulação a 20 TPS: mundo sem jogador em fase Spawned, mundo descarregado e servidor parado não avançam o contador. Não há recuperação de tempo offline. `daylight_cycle=false` não pausa o clima; `weather.cycle=false` congela o contador, preservando o estado e permitindo alterações manuais. Os efeitos do clima vigente continuam ativos com o ciclo pausado.

| Estado | ID histórico | Precipitação | Trovões |
| --- | --- | --- | --- |
| `clear` | 0 | Não | Não |
| `rain` | 1 | Sim | Não |
| `storm` | 2 | Sim | Sim |
| `thunder` | 3 | Não | Sim |

O significado de `thunder` preserva a referência fornecida: para chuva com trovões use `storm`. Aliases: `sunny`/`fine`, `rainy`, `rain_thunder`/`rainy_thunder`, além dos IDs 0..3. Nomes desconhecidos são rejeitados.

## Comandos e permissões

Comando essencial do registro público, proprietário AetherisCore, sem dependência de módulos opcionais:

```text
/weather <clear|rain|storm|thunder> [segundos] [mundo]
/weather query [mundo]
```

`segundos` deve estar entre 1 e 86400. Sem duração explícita usa a configuração do mundo alvo. Para informar mundo numa alteração, informe também a duração: `/weather rain 600 extra`. O jogador atua no próprio mundo e o console no `default`, salvo mundo explícito. A consulta informa ticks restantes e o estado de `cycle`. Mundo inexistente, não carregado ou isolado por falha é recusado sem alteração de contexto/estado.

Permissão: `aetheris.command.weather`, padrão operador/console, avaliada pelo mesmo registro usado pelos demais comandos. Aplica-se também a query. Comandos delegados por plugins WASM usam `server_commands` e a permissão do jogador corrente; não recebem identidade de console.

## Configuração

Todos os campos são opcionais. Adicione ao TOML do respectivo mundo, depois dos demais campos `[gameplay]` e antes de outra seção:

```toml
[gameplay.weather]
cycle = true
min_duration_seconds = 300
max_duration_seconds = 900
storm_chance_percent = 20
lightning_interval_seconds = 30
```

Limites: `1 <= min <= max <= 86400`, chance 0..100, intervalo 0..86400. Intervalo zero desativa raios visuais. Valores inválidos/nomes desconhecidos falham na validação antes de iniciar o servidor. Configurações antigas recebem os padrões. Cada configuração de Realm pode definir seus próprios valores.

## Agricultura, fogo e rede

Chuva e tempestade alimentam automaticamente `World::set_raining`; a precipitação efetiva agora considera o [bioma, altitude e neve](SNOW_AND_BIOMES.md). Chuva alcançando a célula acima do solo hidrata farmland até 7 no sorteio agrícola existente. Tetos, inclusive vidro, bloqueiam a precipitação; chunks ausentes continuam sujeitos à política conservadora agrícola. Trovões secos não hidratam.

Jogadores e mobs em chamas e expostos à chuva são apagados antes do dano periódico de fogo. Contato atual com lava/fogo mantém suas regras. Chuva escurece o cálculo local de luz dos cultivos em 3 níveis; tempestade/trovões em 6, combinado ao relógio solar sem somar dois escurecimentos inteiros. Não reescreve iluminação dos chunks.

O cliente recebe os dois eventos LevelEvent de estado, inclusive STOPs: 3001 inicia chuva, 3002 inicia trovões, 3003 para chuva e 3004 para trovões. Pacote 0x16, evento BE16, XYZ float BE32, dados BE32; intensidades ativas 100000/35000. Sincroniza após login/spawn, troca de mundo e mudança climática, evitando transportar a chuva do mundo anterior. Falha na fila de sincronização provoca desconexão controlada para não manter cliente divergente.

Durante tempestades/trovões, no máximo um raio audiovisual por mundo fica ativo. Cada intervalo avalia apenas uma coluna residente próxima de um jogador, sem gerar chunks ou ler disco. O raio usa AddEntity tipo histórico 93 e Explode 0x15 sem registros de blocos, como o contrato audiovisual de `Lightning::spawnTo` da referência. É removido após 20 ticks, ao limpar o clima ou para o jogador que deixa o mundo. Não integra a população persistente de mobs, não concede drops/XP, não causa dano e não inicia incêndios.

## Plugins e API

`Game::weather_snapshot()` fornece uma cópia limitada do estado do mundo ativo; `Game::set_weather(WeatherKind, ticks)` propõe alteração com causa Api. `Game::active_world_handle()` usa a mesma identidade opaca do snapshot de jogador. `GameEvents.weather` expõe `WeatherChangeEvent`, com proposta readonly e veto. Falha/panic do listener cancela a decisão e remove o listener segundo a política do bus existente.

WASM usa a extensão aditiva **WeatherChange kind 9**, capability `events`, `on_event(9, 0)` e `event_read`. Não existe ator jogador fictício. Payload de 15 bytes little-endian: `world:u64` não zero, `before:u8`, `after:u8`, `cause:u8`, `duration_ticks:u32`. Causas: 1 Cycle, 2 Command, 3 Api. Retorno 1/trap/fuel esgotado veta antes do estado, hidratação e broadcast. Eventos/ações anteriores mantêm os IDs. O SDK oferece `EventKind::WeatherChange` e `weather::WeatherChange::parse` com validação integral sem heap.

Veto natural preserva o estado anterior e agenda nova tentativa após 1200 ticks ativos, sem insistir em todos os ticks. Veto manual retorna erro e preserva estado/contador. A API de compatibilidade `set_agriculture_rain` é apenas override imediato da hidratação; o ciclo reaplica seu estado no próximo tick. Para persistência/rede use `set_weather`.

## Persistência e distribuição

Não há worker nem sistema de plugins paralelo. O clima acompanha Dynamics dentro do `simulation.aesm`, no mesmo DurableBatch/journal de terreno, inventários, recipientes e entidades. Fsync e backups continuam no worker existente. Pausar `save-off` segue a política atual de persistência; shutdown limpo força gravação.

Snapshots sem clima continuam legíveis (AESM0001/0002), recebendo um período limpo no primeiro boot novo. Snapshots com clima usam **AESM0003**, validação estrutural, tamanho e CRC. Binários anteriores recusam esse envelope; downgrade exige restaurar backup integral anterior. Não edite apenas o cabeçalho. Inventário/terreno e o envelope externo do journal não mudam.

Incluído automaticamente no binário e na imagem oficial, sem instalação manual.

## Referência, validação e limites

Referência consultada: [yToqst/PMMP-API-2.0.0-MCPE-0.15.10-](https://github.com/yToqst/PMMP-API-2.0.0-MCPE-0.15.10-) em `65274c89ccbe3708e364b063b8c178c6a2ae452d`, PHAR distribuído no repositório. Arquivos relevantes: `level/weather/Weather.php`, `command/defaults/WeatherCommand.php`, `network/protocol/{Info,LevelEventPacket,ExplodePacket}.php` e `entity/Lightning.php`. O PHAR foi lido como dados com limites/CRC/assinatura, sem executar PHP. Somente fatos de protocolo/IDs/semântica foram usados; implementação PHP não foi incorporada. Sorteio, validação, persistência e unidades do comando seguem o contrato Aetheris acima.

Testes verificam quatro estados, pausa/retomada, limites, permissões, veto nativo/WASM e falhas contidas, mundos independentes, hidratação/cobertura/fogo, recuperação de journal e backup, bytes históricos, raios finitos e sincronização. `scripts/weather_smoke.py` usa servidor real por UDP assinado e faz reinícios; `scripts/check.sh` inclui o cenário. Resultados executados em `docs/validation/weather.json`.

O ciclo agora inclui [neve e precipitação por bioma](SNOW_AND_BIOMES.md), com congelamento, camadas, derretimento e gerador climático opcional. Estações, raios com dano/incêndio/conversão de mobs, incêndios ambientais e paridade integral vanilla permanecem fora desta etapa. O visual/áudio no iPhone original continua **NOT VERIFIED** até teste no aparelho; o protocolo sintético não substitui essa confirmação. Densidade de hospedagem sob carga prolongada não foi medida.
