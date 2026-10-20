# O app fecha ao abrir

## Caso observado

O vídeo enviado em 20/10/2026 mostra a abertura do app seguida de retorno à
Biblioteca de Apps em aproximadamente um segundo. O usuário confirmou que
instalou **somente a IPA, sem nenhuma dylib**. Portanto o fechamento relatado
acontece antes da instalação do Striker Assist e não é evidência de uma falha
deste módulo.

O usuário também confirmou que a versão instalada pela App Store abre normalmente
no mesmo iPhone. A falha está associada ao caminho da IPA externa, mas o vídeo e
essa comparação não distinguem assinatura, pacote ou exceção de inicialização.

Na IPA original fornecida, a análise dos 18 binários Mach-O reconhecidos
encontrou arquitetura arm64, nenhum `cryptid` diferente de zero e nenhuma
dependência `@rpath` sem candidato no pacote. O Runner declara iOS mínimo 16.0.
Essa análise não verifica a assinatura refeita pelo ESign, o perfil de
provisionamento ou o comportamento de inicialização do jogo no aparelho.

## Identificar a causa no iPhone

1. Antes de acrescentar uma dylib, compare com a instalação original da App Store
   no mesmo aparelho. Não apague uma instalação com progresso local sem backup.
2. Após reproduzir o fechamento, abra **Ajustes → Privacidade e Segurança →
   Análise e Melhorias → Dados de Análise**.
3. Procure o arquivo mais recente relacionado a `Runner`, `Striker Saga` ou
   `com.kagan.strikersaga`, na hora do teste. O processo se chama Runner, então o
   relatório pode não usar o nome comercial do jogo. Procure também um registro
   `JetsamEvent` no mesmo horário, caso não haja relatório de exceção.
4. Compartilhe o `.ips` correspondente. O vídeo sozinho não traz o erro do
   carregador, a exceção ou o motivo de encerramento do sistema. O relatório
   pode incluir identificadores do aparelho; não é necessário publicar o arquivo
   no repositório.

O campo `Termination Reason`/`termination`, o tipo de exceção e a thread que
encerrou o processo permitem distinguir problemas de assinatura, dependência,
erro nativo, watchdog ou pressão de memória. Não se deve atribuir o fechamento a
uma dessas causas antes de ler o registro correspondente.

O relatório posteriormente recebido identificou falha do dyld ao percorrer
métodos Objective-C. Foram encontradas fatias arm64e malformadas em três
frameworks e preparada uma IPA com as fatias arm64 legíveis já existentes.
Veja [reparo da IPA](../ipa-repair/README.md) e os relatórios de integridade.
Essa nova IPA ainda precisa de assinatura e teste no aparelho. O client só deve
ser testado quando a instalação sem ele conseguir abrir normalmente.

## Compilação ou carregamento do client

- Baixe o artefato `StrikerAssist-arm64` de uma execução **aprovada** do workflow
  **Compilar Striker Assist iOS**. Artefatos de fonte não são dylibs.
- O arquivo para injetar é `build/StrikerAssist.dylib`, e deve ser assinado junto
  com a IPA. Não reutilize uma dylib de diagnóstico do Roblox ou do MCPE.
- O módulo espera o app ficar ativo antes de instalar a sobreposição. Recursos
  Core Image são criados somente quando o usuário inicia a captura.
- A compilação e a validação Mach-O não demonstram compatibilidade no iPhone.
  Se o app abrir sem o módulo e fechar com ele, envie o `.ips` desse novo teste,
  junto da versão do app e do hash/commit do artefato usado.
