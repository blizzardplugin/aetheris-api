# Reparo de compatibilidade da IPA — Striker Saga 1.2.55

[Baixar a IPA preparada para reassinatura](https://github.com/blizzardplugin/aetheris-api/releases/download/striker-saga-1.2.55-arm64-compat-v1/StrikerSaga-1.2.55-arm64-compat.ipa).
O repositório é privado: abra o GitHub autenticado na conta com acesso.

## Diagnóstico e correção

O `.ips` fornecido mostra `EXC_BAD_ACCESS`/`SIGSEGV` em
`objc_visitor::Method::getNameSelRefVMAddr`, durante
`dyld4::optimizeObjCSelectors` e `PrebuiltObjC::make`, antes da inicialização do
jogo. O usuário confirmou que ocorre sem dylib, enquanto a instalação pela
App Store abre. O UUID do Runner no relatório corresponde ao executável da IPA.
O relatório pessoal completo não foi publicado.

A checagem inicial havia coberto apenas os Mach-O thin. A análise posterior de
todas as arquiteturas encontrou três binários universais com fatias arm64e
malformadas, embora o indicador de criptografia delas fosse zero:

| Framework | Cabeçalho inválido na fatia arm64e | Contagem declarada |
| --- | --- | --- |
| FBSDKCoreKit_Basics | `0x9db220ba` em `0xbd40` | 1756406323 |
| FBSDKCoreKit | `0x40e0effa` em `0x13e428` | 272084673 |
| FBAEMKit | `0x3207d911` em `0x34ea8` | 658860664 |

Esses tamanhos/contagens não cabem nas seções de métodos. A inconsistência é
compatível com o acesso inválido do carregador observado no relatório. A
substituição usa **somente os bytes das fatias arm64 já existentes e legíveis**
nos mesmos três arquivos. Não há implementação de descriptografia ou criação de
assinatura, nem alteração de compras, pontuação, lógica do jogo, identificador
do app ou permissões.

## Verificação realizada

- SHA-256 da IPA original fixado no script; entrada diferente é recusada.
- Apenas três membros da IPA substituídos. Os outros 4654 preservam o conteúdo.
- Todas as 4657 entradas foram reabertas, com CRC e hashes de conteúdo conferidos.
- As três fatias escolhidas são cópias exatas de suas contrapartes na entrada.
- A verificação adicional de classes, metaclasses, categorias e seletores
  percorreu 22916 métodos em nove imagens, sem inconsistências estruturais.
- Oito testes do reparador passaram, incluindo entrada inválida, fatias
  sobrepostas/truncadas, hash divergente e preservação dos outros arquivos.

`REPAIR-REPORT.json` registra os arquivos alterados, hashes e verificações;
`OBJC-VALIDATION.json` detalha a análise adicional. **A abertura no iPhone ainda
precisa ser testada.** A validação estática não demonstra ausência de outras
falhas de inicialização.

## Instalar para testar

1. Baixe `StrikerSaga-1.2.55-arm64-compat.ipa` da Release.
2. Importe no ESign e assine novamente a IPA inteira, incluindo os frameworks,
   com o certificado/perfil que você utiliza no aparelho. A assinatura original
   do pacote não vale como assinatura da IPA reconstruída.
3. Se desejar manter a instalação da App Store separada, conserve a escolha de
   identificador separado que já usava no ESign. O reparador não altera o ID.
4. Teste esta IPA **sem nenhuma dylib adicionada**. Depois de confirmar que abre,
   faça um teste separado acrescentando o Striker Assist.
5. Se ainda fechar, compartilhe o novo `.ips` correspondente a essa instalação e
   horário. Isso permite verificar se a falha do carregador mudou ou persiste.

Não é necessário apagar o aplicativo original ou seu progresso para executar o
reparador. A IPA tem cerca de 282 MiB e fica em uma Release, pois excede o limite
de arquivo individual do GitHub para commits comuns.

## Reproduzir com Python 3.11+

```sh
cd strikersaga/ipa-repair
python3 -m unittest -v test_repair.py
python3 repair_ipa.py /caminho/original.ipa /caminho/reparada.ipa --report /caminho/relatorio.json
python3 validate_objc.py /caminho/reparada.ipa --report /caminho/objc.json
```

O CLI é destinado à IPA com hash revisado neste incidente. Ele não transforma
uma IPA arbitrária nem sobrescreve a entrada ou uma saída existente. O arquivo
de saída é escrito temporariamente e só é promovido após validação. O reparador
mantém as demais entradas, incluindo assets e metadados, e não injeta o client.
