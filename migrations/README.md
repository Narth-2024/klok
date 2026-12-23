# Migrations

As migrations SQLite versionadas entram na **Fase 2 (Persistência local)**.

Regras já acordadas:

- IDs UUID v7 gerados na aplicação.
- `PRAGMA foreign_keys = ON` em cada conexão.
- Timestamps em UTC; horários recorrentes como dados civis locais explícitos.
- Salvar alarme e seus agendamentos na mesma transação.
- Um arquivo de migration por mudança de schema, sem editar migrations já aplicadas.
- Backup do banco antes de migrations destrutivas.

O esboço de schema e os ajustes pendentes estão em `docs/DATABASE.md`.
