# Medição de gameplay — movimento, perda e interação

15/10/2026. Comparação do binário anterior (commit 56291d2) com a implementação atual, em processos release reais no mesmo ambiente cloud. Arquivos JSON guardam hashes dos binários e do mesmo template de configuração. Cliente Python independente com NACK/ordenação e relay UDP real; não é Minecraft no iPhone.

| Observação | Antes | Depois |
| --- | ---: | ---: |
| Caminhada: correções no burst | 3 | 0 |
| Voo: correções no burst | 3 | 0 |
| Recuperação de uma perda (ms) | 558.769 | 109.693 |
| Colocação p95 (ms) | 50.160 | 50.463 |
| Efeito de quebra p95 (ms) | 50.670 | 59.226 |

A perda foi de um datagrama do servidor, uma vez por binário, com tráfego posterior suficiente para gerar NACK. O tempo inclui espera pelo tick e entrega ordenada, não só a função de retry. É uma observação controlada, não p95 de perda. Caminhada: quatro posições agrupadas; voo: três posições agrupadas. Corrigir um teleporte de 1000 blocos continuou obrigatório no ensaio.

Colocação/quebra: 12 amostras por binário, p95 por vizinho mais próximo (nesse tamanho, corresponde ao máximo). Não há evidência de melhora sustentada na latência sem perda; os valores continuam próximos do tick de 50 ms, com variação de agendamento. A melhora observada está na recuperação de perda e na ausência de correções indevidas no burst. Não extrapolar para rede real, muitos jogadores ou instâncias.

Condições: 1 cliente, mundo plano, raio 2, protocolo 84/RakNet 8, limite por IP 500 para isolar o algoritmo da cota, sem perda adicional configurada. Template idêntico; portas e diretórios temporários distintos. Sem compilação concorrente iniciada pela tarefa durante as duas medições. Não há controle exclusivo do hardware cloud.

Ambiente observado: Linux-6.18.44-x86_64-with-glibc2.41; CPU AMD EPYC 9V74 80-Core Processor; os.cpu_count=5; cgroup cpu.max=400000 100000; memory.max=34359738368. Esses limites pertencem ao workspace, não ao teste Docker com 512 MiB/2 CPUs. TPS/RSS/limites do processo estão nos JSONs; p95 de execução de tick é o limite superior do bucket Prometheus, não estimativa de amostras individuais.

Antes SHA-256: `3eaa43be6b10f8120162ccb1366c32ba2a0d5db9dec9b9c31041c79413292fdf`.
Depois SHA-256: `8e1967cff905d7dc4d06ca58d4cf747c68b2423df562d3cc983970e912581518`.

Evidências: [antes](gameplay-before.json), [depois](gameplay-after.json), [validação completa](../validation/gameplay-terrain.json).

## Reprodução

```bash
source scripts/dev-env.sh
python3 scripts/gameplay_latency.py --binary /caminho/binario-anterior --config-template /caminho/template-comum.toml --samples 12
python3 scripts/gameplay_latency.py --config-template /caminho/template-comum.toml --samples 12 --verify
```

O template anterior precisa ser reconhecido por ambas as versões; o atual acrescenta gameplay e gerador, que o parser antigo rejeita. Para esta execução, o template foi extraído do commit 56291d2; o binário anterior foi preservado antes do build. Não substitua os hashes por números de outro artefato.

NOT MEASURED: Wi-Fi/iPhone, cliente original com as correções atuais, quatro jogadores com movimento contínuo, fontes históricas/Lua sob carga, densidade e baseline PocketMine. Geração terrain tem testes de integração/persistência e Docker, sem benchmark dedicado de throughput de chunks.
