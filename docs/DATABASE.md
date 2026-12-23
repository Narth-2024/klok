# Banco de dados

> **Status:** planejado para a Fase 2. Nenhuma migration foi aplicada ainda. O SQL abaixo é um ponto de partida já ajustado pela análise crítica da v1.1 e deve ser validado antes da primeira migration.

## Entidades

| Entidade | Campos centrais |
|---|---|
| `alarms` | `id`, `title`, `enabled`, `local_time`, `timezone_id`, `recurrence_type`, `once_date`, `sound_id`, `volume`, `fade_in_ms`, `snooze_minutes`, `created_at`, `updated_at` |
| `alarm_days` | `alarm_id`, `weekday` (1–7) |
| `alarm_occurrences` | `id`, `alarm_id`, `scheduled_at_utc`, `local_datetime`, `status`, `fired_at`, `dismissed_at`, `snoozed_until_utc`, `created_at`, `updated_at` |
| `media_files` | `id`, `path`, `canonical_path`, `title`, `artist`, `album`, `duration_ms`, `format`, `availability`, `fingerprint` |
| `playlists` | `id`, `name`, `created_at`, `updated_at` |
| `playlist_items` | `playlist_id`, `media_id`, `position` |
| `timer_presets` | `id`, `name`, `duration_ms`, `sound_id` |
| `timer_sessions` | `id`, `duration_ms`, `state`, `started_at`, `paused_at`, `remaining_ms`, `updated_at` |
| `app_settings` | `key`, `value_json`, `updated_at` |
| `event_log` | `id`, `event_type`, `entity_id`, `occurred_at`, `details_json` |

## Regras de integridade

- IDs UUID v7 gerados na aplicação (ADR-010), armazenados como `TEXT`.
- `PRAGMA foreign_keys = ON` em toda conexão.
- Índices para alarmes ativos, próximas ocorrências, caminhos de mídia e histórico por data.
- Salvar alarme e atualizar agendamentos na mesma transação.
- Timestamps em UTC; horários recorrentes como dados civis locais explícitos.
- JSON apenas para configurações estruturadas sem colunas próprias.
- Nenhum byte de áudio no SQLite; apenas metadados e caminhos.
- `UNIQUE(alarm_id, scheduled_at_utc)` para idempotência de ocorrências.
- `sound_id` usa `ON DELETE SET NULL` para remover mídia sem quebrar alarme.
- `local_datetime` e `snoozed_until_utc` presentes em `alarm_occurrences`; `once_date` presente em `alarms`.
- Caminhos absolutos normalizados; registrar volume/arquivo quando possível para relink. Caminhos Windows e Linux não são intercambiáveis.
- Mídia ausente vira `availability = 'missing'` sem apagar o registro.
- Não seguir symlinks recursivamente sem opção do usuário.

## Esboço SQL inicial (não é migration final)

```sql
CREATE TABLE media_files (
  id TEXT PRIMARY KEY,
  path TEXT NOT NULL,
  canonical_path TEXT NOT NULL,
  title TEXT,
  artist TEXT,
  album TEXT,
  duration_ms INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0),
  format TEXT,
  availability TEXT NOT NULL DEFAULT 'available'
    CHECK (availability IN ('available', 'missing', 'unreadable')),
  fingerprint TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE alarms (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL DEFAULT '',
  enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
  local_time TEXT NOT NULL,          -- HH:MM[:SS]
  timezone_id TEXT NOT NULL,         -- IANA timezone
  recurrence_type TEXT NOT NULL CHECK (recurrence_type IN ('once', 'weekly')),
  once_date TEXT,                    -- YYYY-MM-DD, obrigatório quando recurrence_type = 'once'
  sound_id TEXT,
  volume REAL NOT NULL DEFAULT 0.75 CHECK (volume >= 0.0 AND volume <= 1.0),
  fade_in_ms INTEGER NOT NULL DEFAULT 0 CHECK (fade_in_ms >= 0),
  snooze_minutes INTEGER NOT NULL DEFAULT 9 CHECK (snooze_minutes >= 0),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  CHECK (
    (recurrence_type = 'once' AND once_date IS NOT NULL)
    OR (recurrence_type = 'weekly' AND once_date IS NULL)
  ),
  FOREIGN KEY (sound_id) REFERENCES media_files(id) ON DELETE SET NULL
);

CREATE TABLE alarm_days (
  alarm_id TEXT NOT NULL,
  weekday INTEGER NOT NULL CHECK (weekday BETWEEN 1 AND 7),
  PRIMARY KEY (alarm_id, weekday),
  FOREIGN KEY (alarm_id) REFERENCES alarms(id) ON DELETE CASCADE
);

CREATE TABLE alarm_occurrences (
  id TEXT PRIMARY KEY,
  alarm_id TEXT NOT NULL,
  scheduled_at_utc TEXT NOT NULL,
  local_datetime TEXT NOT NULL,
  status TEXT NOT NULL CHECK (
    status IN ('scheduled', 'firing', 'fired', 'dismissed', 'snoozed', 'missed', 'cancelled')
  ),
  fired_at TEXT,
  dismissed_at TEXT,
  snoozed_until_utc TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE (alarm_id, scheduled_at_utc),
  FOREIGN KEY (alarm_id) REFERENCES alarms(id) ON DELETE CASCADE
);

CREATE TABLE playlists (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE playlist_items (
  playlist_id TEXT NOT NULL,
  media_id TEXT NOT NULL,
  position INTEGER NOT NULL CHECK (position >= 0),
  PRIMARY KEY (playlist_id, position),
  FOREIGN KEY (playlist_id) REFERENCES playlists(id) ON DELETE CASCADE,
  FOREIGN KEY (media_id) REFERENCES media_files(id) ON DELETE CASCADE
);

CREATE TABLE app_settings (
  key TEXT PRIMARY KEY,
  value_json TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE event_log (
  id TEXT PRIMARY KEY,
  event_type TEXT NOT NULL,
  entity_id TEXT,
  occurred_at TEXT NOT NULL,
  details_json TEXT
);

CREATE INDEX idx_alarms_enabled ON alarms(enabled);
CREATE INDEX idx_occurrences_schedule ON alarm_occurrences(scheduled_at_utc);
CREATE INDEX idx_occurrences_alarm_status ON alarm_occurrences(alarm_id, status);
CREATE INDEX idx_media_canonical_path ON media_files(canonical_path);
CREATE INDEX idx_event_log_occurred_at ON event_log(occurred_at);
```

## Política de migrations

- Um arquivo por mudança, nome sequencial (`0001_init.sql`, `0002_...sql`).
- Nunca editar migration já aplicada.
- Aplicar em transação; backup antes de migrations destrutivas.
- Testes de upgrade e de banco corrompido na Fase 2.
- `user_version`/tabela de migrations controlada pelo SQLx.
