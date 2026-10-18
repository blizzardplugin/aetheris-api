# Glowstone: referência para geração Nether

Referência MIT: https://github.com/GlowstoneMC/Glowstone/tree/e9aeaa46330326f0d3917dce8f9bc4cdd1e434bd

A formulação de densidade (dois campos de 16 oitavas, mistura de 8 oitavas,
viés vertical e interpolação 4×8×4) foi consultada em
`src/main/java/net/glowstone/generator/NetherGenerator.java`.
A implementação Rust, população e gramática de fortalezas são do Aetheris.
O aviso MIT acompanha a distribuição. Não foram incorporadas fontes
proprietárias do Minecraft nem código PHP LGPL do PocketMine.

Essa referência é um gerador Java alternativo. Não estabelece paridade de seed
com o MCPE 0.15.10. PocketMine API 2 (65274c89ccbe3708e364b063b8c178c6a2ae452d)
usa Simplex próprio e não contém fortalezas; foi consultado para IDs/regras históricas.

A referência PocketMine foi conferida sem executar PHP: entrada
`src/pocketmine/level/generator/hell/Nether.php` do `PocketMine-MP.phar`
contido no ZIP do commit indicado. SHA-256 da entrada:
`e809f180bd68aad4ee8169e132e9216b0056ee89971b3ca3a69413b2bf772086`.
O PHAR possui 1103 entradas e nenhuma entrada de geração de fortalezas.
