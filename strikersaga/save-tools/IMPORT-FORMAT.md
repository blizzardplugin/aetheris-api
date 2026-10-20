# Contrato legado identificado na IPA 1.2.55 / build 1026

## Método e alcance

Foram lidos o snapshot Dart AOT da IPA, o pool de constantes e os metadados de
funções. Um leitor local foi compilado com o runtime Dart 3.13.2 correspondente
ao snapshot `0451907c2eaa8467e848c0067bfe8ed4`. Ele desserializou o snapshot
para inspeção; não invocou funções Dart da aplicação.

As instruções ARM64 do importador foram examinadas estaticamente. Os endereços
abaixo são relativos ao Mach-O `App` desta versão e servem como evidência para
revisão. Não são uma API pública nem garantia de estabilidade entre versões.

## Envelope

O `.sssave` é um fluxo GZIP que descomprime para um objeto JSON:

```json
{
  "format": "striker-saga-career",
  "version": 3,
  "sha256": "SHA-256 hexadecimal dos bytes UTF-8 do texto em payload",
  "payload": "{\"metadata\":{...},\"tables\":{...}}"
}
```

`payload` é uma **string JSON**, sem base64 e sem um arquivo SQLite embutido.
As versões aceitas pelo decodificador são 1, 2 e 3; o codificador atual escreve
3. O limite comprimido identificado é 128 MiB e o limite de descompressão é
640 MiB. O checksum é conferido sobre o texto exato do payload antes de
decodificá-lo como JSON.

Evidências no Mach-O:

| Função | Endereço | Evidência |
| --- | --- | --- |
| `CareerSavePackage.decode` | `0xeed4f0` | Descompressão, JSON, formato, versões, hash e validação |
| `CareerSavePackage.encode` | `0xef13f0` | GZIP, versão 3, payload como string JSON escapada |
| `CareerSavePackage._writePayload` | `0xef163c` | Objeto com `metadata` e `tables` |
| `CareerSavePackage._payloadChecksum` | `0xef1738` | SHA-256 do JSON UTF-8 do payload |
| `CareerSavePackage.validate` | `0xee541c` | Esquema e validação dos registros |
| `CareerSavePackage.allowedEntry` | `0xee6e40` | Namespaces e chaves permitidos |
| `CareerSaveTransfer.exportCareerSave` | `0xee73d4` | Metadados e exportação normalizada |
| `CareerSaveTransfer.importCareerSave` | `0xee4164` | Definição de carreira, versões e transação |

## Dados

O esquema de seis tabelas está em `legacy_package.SCHEMA`, transcrito do mapa
constante carregado por `CareerSavePackage.validate` em `0xee545c`.

- `save_entries`: namespace, key, value e updated_at.
- `world_player_chunks`: slot_index, chunk_index, value e updated_at.
- `world_player_deltas`: slot_index, player_id, patch e updated_at.
- `large_json_chunks`: slot_index, collection, record_index, chunk_index, value e updated_at.
- `match_commit_snapshots`: transaction_id, slot_index, namespace, key, value e updated_at.
- `match_commit_large_json_chunks`: transaction_id, slot_index, collection, record_index, chunk_index, value e updated_at.

Os campos binários usam objetos `{"base64":"..."}`. Índices de espaço são
normalizados para zero na exportação; as chaves em `save_entries` perdem o
prefixo `save_slot_N:`. O importador gera o prefixo do espaço escolhido no
destino. Ele exige um único perfil `player_box/current_player` com id e nome.

Os namespaces de perfil, liga e vida são permitidos. As configurações são
limitadas a quatro chaves de carreira e ao prefixo `discovery_`; `_meta` aceita
as chaves de transações de partida e recibos identificadas no código.
Transações pendentes, definições de carreira, registros de competição e mundos
empacotados têm validações adicionais. A ferramenta experimental recusa esses
casos, em vez de afirmar que os converte.

## Limites da tentativa produzida

A carreira examinada disponibiliza 439 registros de jornada, mas o estado do
mundo está em `v2_state.sqlite`, fora do esquema legado. A ferramenta gera um
pacote com esses 439 registros e cinco tabelas vazias, preservando as versões
de armazenamento originais, ambas iguais a 2. Não inventa uma definição legada
nem um recibo de integridade para substituir o mundo V2.

O vínculo atual do jogador aponta para um clube `v2:club:...`. A resolução
desse clube ao abrir uma carreira pelo motor legado ainda é incerta. Também
falta `presentation/pack.zip` no ZIP original; esse arquivo não foi recuperado.

Foram conferidos o envelope, o hash, a correspondência dos registros e as
regras estruturais implementadas em Python. **Não houve execução do validador
Dart original, importação no iPhone ou abertura da carreira resultante.**
A tentativa não deve ser descrita como migração integral ou importação já
homologada.
