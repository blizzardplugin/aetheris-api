# Goldens de geração nature-v1

As quatro fixtures `nature-*.columns.zlib` são payloads históricos completos de 83204 bytes, comprimidos com zlib. Foram reproduzidas diretamente por `NatureGenerator::new(12345).generate(ChunkPos::from_block(x,z))`, nas coordenadas de `scripts/nature_smoke.py`. Antes da gravação, cada SHA-256 completo foi conferido contra os hashes já presentes nesse teste; nenhum checksum foi alterado.

O teste confere novamente os hashes das fixtures e compara IDs, metadata, heightmap, biomas e extras dos chunks transmitidos. Só os intervalos de luz `[49152,81920)` são separados: agora são campos dinâmicos, verificados nos testes de iluminação e em `fluid_physics_smoke.py`. Assim, diferenças na geração continuam falhando mesmo quando a propagação de luz já alterou os nibbles transmitidos.

As três fixtures `landscape-*.columns.zlib` contêm 25 chunks cada, ordenados por `(chunk_x, chunk_z)` no raio dois dos centros de `scripts/landscape_smoke.py`. Foram reproduzidas por `LandscapeGenerator::new(12345)` e todos os hashes completos também correspondem exatamente aos goldens anteriores. Reinício compara o terreno integral fora dos dois canais de luz, que convergem independentemente do instante de transmissão.
