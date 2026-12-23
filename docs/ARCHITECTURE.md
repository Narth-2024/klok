# Arquitetura

## Visão geral

Klok usa arquitetura hexagonal (ports and adapters). O domínio e os casos de uso são Rust puro; a interface React conversa com o shell Tauri por comandos e eventos tipados; adaptadores concretos implementam portas para relógio, persistência, áudio, mídia e integração nativa.

```text
React + TypeScript (apps/desktop/src)
        │  invoke / listen
        ▼
Tauri Shell (apps/desktop/src-tauri — klok-tauri)
        │
        ├── Application (klok-application)
        │     ├── Use cases (GetClockSnapshot, ...)
        │     └── Ports (Clock, Scheduler, Repositories, Audio)
        │
        ├── Domain (klok-domain)
        │     ├── Alarm, Recurrence, LocalTime, Weekday
        │     ├── AlarmOccurrence / regras de recorrência (Fase 1)
        │     ├── Timer / Stopwatch (Fase 1)
        │     └── Domain errors / events
        │
        ├── Infrastructure (klok-infrastructure)
        │     ├── SystemClock (implementado)
        │     ├── SQLite / SQLx (Fase 2)
        │     ├── Audio Rodio/CPAL/Symphonia (Fase 4)
        │     └── Media metadata (Fase 3)
        │
        └── Platform (klok-platform)
              ├── Windows scheduler / startup / tray (Fase 5)
              ├── Linux scheduler / startup / tray (Fase 5)
              └── Android bridge (Fase 8)
```

## Crates

| Crate | Responsabilidade | Estado atual |
|---|---|---|
| `klok-domain` | Entidades, value objects, regras puras, erros de domínio | `Alarm`, `AlarmSchedule`, `AlarmOccurrence`, `Timer`, `Stopwatch`, recorrência/DST, IDs determinísticos e relógio monotônico |
| `klok-application` | Casos de uso e portas/interfaces | Portas `Clock`, `SchedulerPort` e repositories assíncronos (`AlarmRepository`, `OccurrenceRepository`, `SettingsRepository`, `TimerRepository`); casos de uso de relógio, agendamento e disparo idempotente; `FakeClock`/fakes de teste |
| `klok-infrastructure` | Implementações concretas de portas | `SystemClock`; `SqliteDatabase` (migrations embutidas, integridade, FK/WAL); repositories SQLx de alarmes, ocorrências, configurações e timers |
| `klok-platform` | Traits e adaptadores específicos de SO | Detecção básica de SO/arquitetura; adaptadores nativos na Fase 5 |
| `klok-tauri` | Composição, comandos, eventos, DTOs IPC | Comando `clock_get_current`, `AppState`, janela e capabilities |

Divisões futuras (`klok-alarm`, `klok-timer`, `klok-audio`, `klok-media`, `klok-storage`) só serão feitas quando houver necessidade real; ver ADR-008.

## Regras de dependência

- `klok-domain` não importa Tauri, React, SQLx, Rodio nem APIs de SO.
- `klok-application` depende de traits (portas), não de implementações concretas.
- Infraestrutura e plataforma implementam portas da aplicação.
- Comandos Tauri validam entrada, chamam casos de uso e convertem erros para DTOs estáveis.
- DTOs de IPC não são entidades de domínio.
- Operações longas (scan de pasta, metadados, importação, banco) rodam de forma assíncrona/em worker, nunca bloqueando a UI.
- `unsafe_code = "forbid"` em todo o workspace; lints em `[workspace.lints]`.

## Fluxo vertical implementado

1. `App.tsx` chama `invoke<ClockDto>("clock_get_current")` ao montar e a cada 30 s.
2. `klok-tauri` recebe o comando, consulta `AppState` e executa `GetClockSnapshot`.
3. `GetClockSnapshot` usa a porta `Clock` (implementada por `SystemClock`) e devolve `ClockSnapshot` (UTC, hora civil com offset, weekday, timezone IANA).
4. O comando converte o snapshot em `ClockDto` (`camelCase`) e o frontend exibe o horário.
5. O mostrador grande relê `new Date()` a cada segundo (fonte de verdade é o relógio do sistema; nunca há acúmulo artificial de ticks).

## Estratégia de tempo

Ver [ADR-009](ADR/009-estrategia-de-tempo.md). Em resumo: instante absoluto em UTC, horário civil + timezone IANA para recorrência, relógio monotônico para durações e política DST explícita e testada.

## Contratos IPC

### Implementado

- Comando `clock_get_current` → `ClockDto { utcIso, localIso, localDate, localTime, weekdayIso, timezoneId, utcOffsetSeconds, unixTimestampMs }`.

### Planejado (roadmap)

- **Clock:** `clock_get_current`, `clock_get_settings`, `clock_update_settings`.
- **Alarms:** `alarm_list`, `alarm_get`, `alarm_create`, `alarm_update`, `alarm_delete`, `alarm_set_enabled`, `alarm_snooze`, `alarm_dismiss`, `alarm_get_next_occurrences`.
- **Timer:** `timer_start`, `timer_pause`, `timer_resume`, `timer_cancel`, `timer_list`, `timer_save_preset`.
- **Stopwatch:** `stopwatch_start`, `stopwatch_stop`, `stopwatch_reset`, `stopwatch_lap`, `stopwatch_get_state`.
- **Audio:** `audio_preview`, `audio_stop_preview`, `audio_get_devices`, `audio_set_output`, `audio_set_volume`, `audio_stop_alarm`.
- **Media:** `media_add_files`, `media_scan_directory`, `media_list`, `media_search`, `media_remove_reference`, `media_relink`, `playlist_create`, `playlist_update`, `playlist_delete`.
- **Settings/System:** `settings_get`, `settings_update`, `settings_get_platform_status`, `system_get_capabilities`, `system_request_permissions`, `system_set_autostart`, `system_get_autostart`, `system_minimize_to_tray`.

Eventos planejados: `clock:tick`, `alarm:scheduled`, `alarm:triggered`, `alarm:dismissed`, `alarm:snoozed`, `alarm:error`, `timer:tick`, `timer:completed`, `audio:state`, `media:scan-progress`, `system:capabilities-changed`.

### Erros

Categorias: `validation`, `not_found`, `permission_denied`, `unsupported`, `io`, `audio`, `database`, `scheduler`, `internal`. Erros tipados, sem stack traces ou caminhos sensíveis desnecessários. Operações de scan retornam `job_id` e publicam progresso por evento.

## Segurança Tauri

- Somente capabilities necessárias (`capabilities/default.json` usa `core:default`).
- Validar caminhos no backend; não aceitar shell arbitrário nem permissões amplas de filesystem.
- Revisar plugins e dependências antes de cada release.
- CSP restritiva será definida quando a UI passar a carregar conteúdo além do bundle local (hoje `csp: null` é provisório).

## Testes

- Unitários Rust: regras de domínio, tempo, DST, recorrência, transições de estado.
- Integração de caso de uso: `crates/*/tests` com relógio/agendador falsos.
- Integração de persistência: `tests/integration/tests/phase2_persistence.rs` (CRUD transacional, FK/cascata, ocorrências, settings, timers, upgrade v1→v2, banco corrompido).
- Frontend: Vitest + Testing Library.
- E2E: Playwright / `tauri-driver` a partir da Fase 6/7.
- Plataforma: matriz manual documentada (boot, resume, tray, áudio, permissões).

## Persistência local (Fase 2)

- `SqliteDatabase::open(path)` cria o diretório se necessário, abre conexões com `foreign_keys = ON`, WAL, `busy_timeout`, verifica `PRAGMA integrity_check` e aplica as migrations embutidas (`migrations/`).
- Erros de integridade retornam `AppError::DatabaseCorrupted`; falhas de migration retornam `AppError::Migration`; demais falhas retornam `AppError::Database`.
- `SqliteAlarmRepository` salva alarme + `alarm_days` na mesma transação e usa `ON DELETE CASCADE` para dias/ocorrências.
- `SqliteOccurrenceRepository` usa o `occurrence_id` determinístico como chave e respeita `UNIQUE(alarm_id, scheduled_at_utc)`.
- Portas de persistência são assíncronas (`async-trait` + SQLx/Tokio) — ver ADR-013; relógio e scheduler continuam síncronos por enquanto.
- `SqliteTimerRepository` persiste `TimerSnapshot` com tempo restante e metadados UTC, separando o relógio monotônico em memória da durabilidade.

## Próximos passos técnicos (Fase 3)

1. Implementar importação/scanner de arquivos de mídia locais com paths normalizados e verificação de permissões.
2. Extrair metadados e duração; persistir em `media_files` via repository SQLx.
3. Implementar busca, playlists e detecção de arquivo ausente/relink.
4. Expor progresso de scan incremental por job e proteger operações longas fora da thread da UI.
