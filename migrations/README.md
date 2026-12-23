# Migrations

Migrations SQLite versionadas do Klok, embutidas no binário via `sqlx::migrate!` durante `SqliteDatabase::open`.

Regras:

- Um arquivo por mudança, nome sequencial (`0001_core_schema.sql`, `0002_query_indexes.sql`, `0003_media_scan_metadata.sql`, ...).
- Nunca editar uma migration já aplicada; crie a próxima.
- Aplicadas em transação pelo SQLx; `PRAGMA foreign_keys = ON` em cada conexão.
- IDs UUID v7 gerados na aplicação; ocorrências usam ID determinístico.
- Timestamps em UTC; horários recorrentes como dados civis locais explícitos + timezone IANA.
- Salvar alarme e seus dias de repetição na mesma transação (`SqliteAlarmRepository::save`).
- Backup antes de migrations destrutivas; a abertura verifica `PRAGMA integrity_check` e retorna erro tipado se o arquivo estiver corrompido.

- `0001_core_schema.sql` — tabelas iniciais: mídia, alarmes, dias, ocorrências, playlists, timers, settings e log de eventos.
- `0002_query_indexes.sql` — índices para alarmes ativos, agenda, status de ocorrências, mídia, timers e log.
- `0003_media_scan_metadata.sql` — adiciona `file_size_bytes` e `modified_at_utc` para scan incremental, troca o índice de caminho canônico por um índice único e cria índices de disponibilidade/título/playlists.

O schema detalhado e as regras de integridade estão em `docs/DATABASE.md`.
