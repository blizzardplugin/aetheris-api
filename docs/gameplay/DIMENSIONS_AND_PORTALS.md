# Dimensões e portais históricos

Implementação para MCPE **0.15.10, protocolo 84**: Overworld=0 e Nether=1. O End não faz parte dessa versão do cliente. Dimensões adicionais importadas continuam disponíveis como mundos independentes; não recebem números de dimensão inventados.

## Configuração

No TOML principal, dentro da seção `[world]` existente:

```toml
dimension = "overworld" # padrão, opcional
portal_target = "nether"
```

No `aetheris.yml` ao lado do TOML principal:

```yaml
worlds:
  nether:
    config: nether.toml
```

`nether.toml` é uma configuração completa, com diretório próprio e pareamento recíproco:

```toml
[world]
path = "../data/nether"
dimension = "nether"
portal_target = "default"
generator = "flat" # ou gerador existente/terreno importado; não cria terreno vanilla
cache_mb = 16
view_distance = 2
spawn = [0.5, 4.0, 0.5]
```

As demais seções podem ser copiadas do TOML principal. Portas dos mundos secundários são ignoradas. O destino deve constar do catálogo permitido e ser de dimensão oposta; a engine o carrega sob demanda. Não é necessário habilitar WorldTP ou WorldManager. Sem `portal_target`, o mundo mantém seu funcionamento e seus portais não iniciam viagens. A primeira abertura vincula a dimensão ao save em `dimension.aerd`; mudar a configuração de um save já vinculado é recusado.

Para terreno e fortalezas em um **novo** mundo Nether, existe agora
`generator = "nether"` com `spawn_on_surface = true`, conforme
[NETHER_GENERATION](../world/NETHER_GENERATION.md) e `config/nether.toml`.
Esse gerador não reproduz o MCPE vanilla pela mesma seed. O exemplo plano
acima e os mundos existentes continuam válidos, sem troca implícita do algoritmo.

A migração offline reconhece o Nether como -1 no Anvil e 1 no LevelDB e gera os dois lados da configuração. O relatório expõe `network_dimension` explicitamente; o End Anvil de ID 1 continua como mundo independente com regras Overworld, sem inventar suporte ao End no protocolo 84. A ativação exige incorporar também o fragmento de configuração principal emitido pela migração; consulte [MIGRATION.md](../world/MIGRATION.md).

## Portais e viagem

Molduras de obsidiana aceitam interiores de **2×3 até 21×21**, nos dois eixos, com cantos opcionais. Isqueiro e carga de fogo consomem/desgastam itens pelas transações existentes. Fogo dentro de uma moldura válida acende seu interior; remover parte do portal ou moldura desativa os blocos restantes. O eixo vem da geometria, inclusive em portais antigos com metadata zero.

Survival exige 80 ticks de contato; creative não exige espera. O cooldown é de 300 ticks fora do portal e é renovado enquanto o corpo permanece nele. A relação horizontal é 8:1. A busca consulta portais válidos até 128 blocos do destino e tenta construir a até 16 blocos, com plataforma de segurança quando necessária. Preserva posição relativa e gira orientação/impulso quando os eixos diferem. Terrain desconhecido, colisões, contêineres, tiles e entidades impedem construções destrutivas. Mundos importados finitos não ganham chunks fabricados.

Jogadores, mobs desmontados, itens, XP, TNT, blocos em queda e veículos vazios usam o mesmo coordenador. Veículos com passageiros, entidades cuja interface está aberta e anzóis não atravessam. O retorno de um jogador morto no Nether usa o spawn válido do Overworld pareado e as regras de morte/inventário existentes. O ACK histórico SpawnNether não concede vida nem autoridade de teleporte.

O cliente já conectado recebe **ChangeDimension 0x36**, dimensão u8, três f32 big-endian e byte final zero; não recebe um segundo StartGame na troca de dimensão. A reconexão segue o registro de custódia e começa com StartGame na dimensão correta.

## Regras dimensionais

- Nether não tem luz solar, chuva, neve ou raios climáticos. Propagação de luz artificial permanece ativa; calor ainda derrete gelo em ar.
- Água de baldes/dispenser evapora sem apagar o bloco substituível à frente. Esponjas molhadas secam ao serem colocadas.
- Lava usa prazo de dez ticks e perda horizontal de um nível, alcançando sete blocos; prazos já persistidos são respeitados.
- Ativar uma cama explode com força cinco pelo motor de resistência, dano e fogo existente, com veto de plugins e sem drop da cama.
- Spawn natural utiliza pigman, ghast e magma cube nas condições residentes; não cria animais do Overworld. Spawners históricos continuam ativos.
- Mapas criados no Nether usam raster decorativo e marcadores giratórios. Mapas levados a outra dimensão conservam sua origem; voltam a atualizar ao retornar. Mapas importados explicitamente congelados continuam congelados.

Isso não acrescenta um gerador vanilla de terreno/fortalezas nem certifica todas as diferenças de física da engine. A referência PocketMine API 2 também contém partes incompletas; seu código não constitui uma especificação completa de vanilla. Referência consultada: [PMMP API 2 / MCPE 0.15.10](https://github.com/yToqst/PMMP-API-2.0.0-MCPE-0.15.10-), revisão `65274c89`.

## Custódia, falhas e API

Inventário, armadura, hotbar, XP, efeitos, vida e documentos referenciados viajam juntos. O perfil de origem fica vazio e um marcador encaminha futuros logins ao dono atual. **Um inventário ou perfil independente já existente no destino é protegido: a viagem é recusada**, sem sobrescrevê-lo. WorldTP manual mantém o contrato anterior de perfis separados por mundo. Para conciliar perfis independentes, guardar seus recursos antes de iniciar a viagem.

Cada viagem drena os journals, congela temporariamente a simulação e entrega os dois stores exclusivos a um worker de custódia. Busca de disco, fsync e commit não executam no tick principal. O redo **AETR0001** guarda ambos os lotes, com CRC, limites e identidades dos estados anteriores/posteriores. Na inicialização, a recuperação termina antes dos workers/login e só acessa diretórios explicitamente configurados. Corrupção, raízes desconhecidas ou estado divergente interrompem a recuperação; não se apagam arquivos para continuar. Uma falha após preparar o redo encerra a engine sem regravar snapshots antigos.

Backups incluem dimensão e marcadores de jogadores. Para restaurar mundos pareados, preservar/restaurar **todos os mundos e configurações do mesmo checkpoint com o servidor parado**. Backups individuais em instantes diferentes não são um snapshot global da dupla. Não apagar `pending.aetr`, `incoming.aetr` ou `traveler_*.aetr`, nem mudar seus caminhos manualmente.

Plugins nativos recebem `DimensionTravelEvent`; WASM/Lua recebem o evento **kind 21** pelo mesmo dispatcher e pelas mesmas permissões de eventos. Veto/falha acontece antes da mudança de custódia. Alterações de moldura usam o lote público de blocos, causa **Portal=28**, autorizado integralmente antes de mutar qualquer parte. Nenhuma API paralela de plugins foi criada. Contrato binário em [ABI_V1.md](../plugin-api/ABI_V1.md).

## Verificação

Testes nativos cobrem geometrias/eixos, limites, veto do último lote, aquecimento/cooldown, inventários/documentos, respawn, entidades/veículos e falhas após preparar custódia. Storage testa interrupções em seis fases, recuperação idempotente, corrupção, destinos divergentes e backup. `scripts/portals_smoke.py` verifica por UDP a ignição, pacote histórico, custódia de ida/volta, luz, cooldown e reconexão após reinício. A suíte oficial também mantém os cenários de migração Anvil/LevelDB e transição PHP. Validação visual e gestos no cliente original iPhone/Android continuam **NOT VERIFIED**.
