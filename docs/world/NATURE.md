# Árvores, vegetação e ravinas — nature-v1

AETHERIS ENTERPRISE — Engenharia brasileira. Desempenho sem fronteiras.

`nature` compõe o subsolo existente, ravinas próprias, carvalhos/bétulas e plantas. Usa somente blocos históricos e colunas 16×16×128: ravina é uma disposição de blocos/ar, não uma extensão do protocolo ou dependência de cliente moderno. Aparência no iPhone: NOT VERIFIED, adiada pelo operador para o teste integrado.

## Ravinas

Candidatos vêm de células globais de 192 blocos com seleção por seed. Têm eixo principal, comprimento de aproximadamente 80..126 blocos, largura base de 8..14, meandros inteiros e extremidades afuniladas. Fundo e paredes variam ao longo do corte. Há tipos a céu aberto e subterrâneo; este conserva dez blocos de teto por coluna. O fundo começa a partir de Y=5 e preserva bedrock.

O halo consulta candidatos até 96 blocos além do chunk e escreve somente no próprio chunk. Não depende da ordem de carregamento. A seleção evita interceptar a área protegida de 32 blocos em torno do spawn padrão (0,0). Outros spawns são validados no terreno real, sem garantia universal. Não há líquidos/lava ou física de queda; não reproduz a geração vanilla posterior.

## População

Árvores usam células de oito blocos e candidatos por bioma/seed; florestas recebem mais candidatos que planícies, desertos/montanhas não recebem árvores. Encostas fortes e cortes de ravina abertos são evitados. Copas usam halo de dois blocos e prioridades determinísticas, sem escrita em vizinhos. Troncos ID 17 usam variantes 0/2; folhas ID 18 têm flag persistente. Grama e flores são atravessáveis; folhas sólidas atenuam skylight vertical.

Ainda não há crescimento de mudas, queda de folhas, drops, todas as espécies ou propagação lateral de luz. O spawn padrão fica livre de população próxima. Iluminação de tochas e física completa dependem de etapas próprias.

## Ativação posterior

Novo diretório e identidade `nature-v1`; os quatro geradores anteriores permanecem disponíveis. Preserve autenticação e volume. A tabela abaixo é configuração TOML, não comando PowerShell:

```toml
[world]
path = "../data/world-nature"
cache_mb = 16
view_distance = 2
chunks_per_tick = 2
seed = 12345
generator = "nature"
spawn_on_surface = true
spawn = [0.5, 4.0, 0.5]
```

Preset completo: config/nature.toml. Use o [roteiro Windows](BIOMES.md#ativar-no-windowsdocker-sem-perder-o-mundo-atual) com essa tabela e preserve legacy_local se já utilizado. Não é necessário atualizar/testar entre etapas; pode aguardar a rodada integrada.

## Verificação

```bash
source scripts/dev-env.sh
cargo test --locked -p aetheris-world -p aetheris-game
cargo run --locked --release -p aetheris-world --example nature_probe
python3 scripts/nature_smoke.py
python3 scripts/catalog_smoke.py
cargo run --locked --release -p aetheris-world --example generation_bench
```

O probe localiza fixtures no gerador real. Seed 12345: árvore em (-1019,-1013), ravina subterrânea em (-1024,898), ravina aberta em (-849,-309). O teste UDP inicia nesses pontos e valida spawn, 25 chunks, troncos/folhas, corte/teto/fundo. Essas coordenadas não são um comando de teleporte disponível no servidor.

O [catálogo de itens](../gameplay/ITEMS.md) tem contrato separado. A solicitação de todas as mecânicas permanece PARTIAL: geração/catálogo não implementam survival, crafting, efeitos, veículos, redstone ou transações completas.
