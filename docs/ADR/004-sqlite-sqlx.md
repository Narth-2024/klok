# ADR-004 — SQLite + SQLx para persistência local

- **Status:** Aceita — implementada na Fase 2
- **Data:** 2026-12-23 (implementação concluída na Fase 2)

## Contexto

Alarmes, ocorrências, biblioteca de mídia, playlists e configurações precisam sobreviver ao fechamento do app e a reinicializações, sem servidor ou conta.

## Decisão

Usar SQLite local com SQLx, migrations versionadas e repositories atrás de portas da aplicação. O banco fica no diretório de dados da aplicação (via APIs do sistema), nunca em caminho absoluto fixo. Foreign keys habilitadas em cada conexão; timestamps em UTC; horários recorrentes como dados civis locais explícitos; dados estruturados em JSON apenas quando não justificarem colunas próprias; nenhum byte de áudio armazenado no banco.

## Consequências

- Arquivo único, offline, transações ACID e fácil backup/exportação.
- É necessário definir migrations, índices, constraints e testes de upgrade/corrupção antes do CRUD.
- O schema inicial corrigido e o esboço SQL estão em `docs/DATABASE.md`.
- Acesso ao banco e migrações rodam fora da thread da UI.
