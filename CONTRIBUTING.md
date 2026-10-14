# Desenvolvimento

Leia `docs/IMPLEMENTATION_STATUS.md` antes de escolher uma tarefa. Use Rust 1.99.0 e o lockfile; rode `bash scripts/check.sh`. Em ambiente Codex: `source scripts/dev-env.sh` prepara PATH/CARGO_HOME/RUSTUP_HOME. A tarefa já é isolada: use o checkout existente, sem criar worktrees por padrão.

Implemente em mudanças coesas e testáveis. Preserve verificações de TLS, checksums e assinaturas. Não declare suporte MCPE por teste de bind ou cliente sintético. Documente protocolo consultado/licença sem copiar código incompatível.

Interfaces técnicas usam inglês, comunicação operacional PT-BR e catálogos com en-US. Ao alterar contrato/API, execute `python3 scripts/update_compatibility.py`; a CI verifica se o relatório gerado está atualizado. Atualize status, portas de aceitação e limites de segurança junto com o código.
