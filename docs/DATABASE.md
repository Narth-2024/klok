# Banco de dados

> **Status:** implementado nas Fases 2 e 3 e integrado ao shell Tauri/UI desde a Fase 6. As migrations ficam em `migrations/` e são embutidas no binário via `sqlx::migrate!`; o SQL canônico é `migrations/0001_core_schema.sql` (tabelas), `0002_query_indexes.sql` (índices) e `0003_media_scan_metadata.sql` (campos de scan incremental e índice único de caminho canônico). A Fase 7 adiciona exportação/importação de backup sem criar nova migration.

## Entidades

| Entidade | Campos centrais |
|---|---|
| `alarms` | `id`, `title`, `enabled`, `local_time`, `timezone_id`, `recurrence_type`, `once_date`, `sound_id`, `volume`, `fade_in_ms`, `snooze_minutes`, `created_at`, `updated_at` |
| `alarm_days` | `alarm_id`, `weekday` (1–7) |
| `alarm_occurrences` | `id`, `alarm_id`, `scheduled_at_utc`, `local_datetime`, `timezone_id`, `status`, `fired_at`, `dismissed_at`, `snoozed_until_utc`, `created_at`, `updated_at` |
| `media_files` | `id`, `path`, `canonical_path` (único), `title`, `artist`, `album`, `duration_ms`, `format`, `availability`, `fingerprint`, `file_size_bytes`, `modified_at_utc`, `created_at`, `updated_at` |
| `playlists` | `id`, `name`, `created_at`, `updated_at` |
| `playlist_items` | `playlist_id`, `media_id`, `position` |
| `timer_presets` | `id`, `name`, `duration_ms`, `sound_id` |
| `timer_sessions` | `id`, `duration_ms`, `state`, `started_at`, `paused_at`, `remaining_ms`, `updated_at` |
| `app_settings` | `key`, `value_json`, `updated_at` |
| `event_log` | `id`, `event_type`, `entity_id`, `occurred_at`, `details_json` |

## Regras de integridade

- IDs UUID v7 gerados na aplicação (ADR-010), armazenados como `TEXT`; ocorrências usam UUID v5 determinístico.
- `PRAGMA foreign_keys = ON` em toda conexão (configurado em `SqliteConnectOptions`).
- WAL, `busy_timeout` de 5 s e `PRAGMA integrity_check` na abertura.
- Índices para alarmes ativos, próximas ocorrências, status de ocorrências, caminhos de mídia, disponibilidade/título de mídia, playlists, timers e histórico por data.
- `media_files.canonical_path` é único (`idx_media_canonical_path_unique`): o caminho canônico é a chave natural para importação incremental e relink; `availability` usa `available`, `missing` ou `unreadable`.
- `media_files.file_size_bytes` + `modified_at_utc` permitem pular arquivos inalterados no scan incremental sem reprocessar metadados; `fingerprint` guarda SHA-256 do conteúdo para identificar o mesmo arquivo após mover/renomear.
- `playlist_items` guarda apenas referências ordenadas (`position`) com `ON DELETE CASCADE` ao remover playlist ou mídia; nunca toca no arquivo original.
- Salvar alarme e seus dias de repetição ocorre na mesma transação (`SqliteAlarmRepository::save`); falhas revertem tudo.
- Timestamps em UTC; horários recorrentes como dados civis locais explícitos (`HH:MM:SS` + IANA timezone).
- JSON apenas para configurações estruturadas sem colunas próprias (`app_settings.value_json`); o adapter valida via `serde_json`.
- Nenhum byte de áudio no SQLite; apenas metadados e caminhos.
- `UNIQUE(alarm_id, scheduled_at_utc)` e chave primária determinística para idempotência de ocorrências.
- `sound_id` usa `ON DELETE SET NULL`; dias e ocorrências usam `ON DELETE CASCADE` ao remover o alarme.
- `alarm_occurrences.local_datetime` guarda RFC 3339 com offset local e `timezone_id` guarda o IANA timezone para reconstruir `DateTime<Tz>` sem ambiguidade.
- `timer_sessions` guarda estado/restante e timestamps UTC de parede; o relógio monotônico do domínio permanece em memória.
- Migrations nunca editam uma versão aplicada; alterações futuras criam novo arquivo numerado.

## Migrations aplicadas

- `0001_core_schema.sql` — cria todas as tabelas acima com checks, chaves e FKs.
- `0002_query_indexes.sql` — cria os índices de consulta.
- `0003_media_scan_metadata.sql` — adiciona `file_size_bytes` e `modified_at_utc`, cria índice único em `canonical_path` e índices `idx_media_availability`, `idx_media_title` e `idx_playlists_name` (preservando dados existentes de bancos v1/v2).

## Política de migrations e recuperação

- Um arquivo por mudança, nome sequencial (`0001_...sql`, `0002_...sql`, `0003_...sql`).
- Nunca editar migration já aplicada.
- SQLx aplica cada migration em transação e controla versões/checksums em `_sqlx_migrations`.
- Backup antes de migrations destrutivas em releases futuros.
- Arquivo de banco corrompido retorna `AppError::DatabaseCorrupted` sem panic; o chamador pode exibir erro, restaurar backup ou recriar o banco.
- Upgrade de schema preservando dados, rollback transacional, cascata de FK, reabertura e corrupção são cobertos em `tests/integration/tests/phase2_persistence.rs` e no upgrade v2→v3 em `tests/integration/tests/phase3_media_library.rs`.
- Após aplicar migrations, `SqliteDatabase` consulta `PRAGMA schema_version` para forçar o driver SQLite/SQLx a atualizar metadados de colunas em cache antes da primeira consulta `SELECT *`.

## Backup e restauração (Fase 7)

- O backup é um **arquivo JSON fora do banco** (`format: "klok-backup"`, `version: 1`) com `exportedAt`, `appVersion`, `alarms`, `media`, `playlists` e `settings`. Ele não contém bytes de áudio, caminhos de banco, timers, ocorrências nem cronômetro.
- A exportação lê o banco via repositórios (`AlarmRepository`, `MediaRepository`, `PlaylistRepository`, `SettingsRepository`) e filtra chaves de settings legadas/desconhecidas para manter o arquivo importável.
- A importação valida e reconstrói as entidades de domínio **antes** de tocar no banco: IDs únicos, caminho canônico único, recorrência/timers/valores dentro dos limites, referências de playlist existentes, `soundId` inexistente limpo para `None` e settings validados por `klok_application::settings::validate_setting`.
- `SqliteBackupRepository::replace_all` executa a substituição em **uma única transação**: limpa `playlists` → `alarms` → `media_files` → `app_settings` e reinsere na ordem segura de FK (`media_files` → `alarms`/`alarm_days` → `playlists`/`playlist_items` → `app_settings`). Qualquer falha (por exemplo FK de playlist) reverte tudo, preservando os dados anteriores.
- A UI mostra um preview/resumo e exige confirmação (`role="alertdialog"`) antes de substituir os dados; após importar, o backend para alarmes tocando, reaplica volume master/close-to-tray, reconcilia o scheduler e emite `scheduler://reconciled`.
- Cobertura em `tests/integration/tests/phase7_backup.rs` (round-trip, rejeição de casos inválidos sem alteração, limpeza de som órfão, rollback transacional e exclusão de dados transitórios).
