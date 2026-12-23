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
        │     ├── Use cases (GetClockSnapshot, ScanMediaLibrary, PlaylistService, ...)
        │     └── Ports (Clock, Scheduler, Repositories, MediaScanner, Audio)
        │
        ├── Domain (klok-domain)
        │     ├── Alarm, Recurrence, LocalTime, Weekday
        │     ├── AlarmOccurrence / regras de recorrência (Fase 1)
        │     ├── Timer / Stopwatch (Fase 1)
        │     ├── MediaFile / MediaMetadata / Playlist (Fase 3)
        │     └── Domain errors / events
        │
        ├── Infrastructure (klok-infrastructure)
        │     ├── SystemClock (implementado)
        │     ├── SQLite / SQLx (Fase 2)
        │     ├── Media scanner / lofty (Fase 3)
        │     └── Audio Rodio/CPAL/Symphonia (Fase 4)
        │
        └── Platform (klok-platform)
              ├── Windows scheduler / startup / tray (Fase 5)
              ├── Linux scheduler / startup / tray (Fase 5)
              └── Android bridge (Fase 8)
```

## Crates

| Crate | Responsabilidade | Estado atual |
|---|---|---|
| `klok-domain` | Entidades, value objects, regras puras, erros de domínio | `Alarm`, `AlarmSchedule`, `AlarmOccurrence`, `Timer`, `Stopwatch`, `MediaFile`, `MediaMetadata`, `MediaAvailability`, `Playlist`, `AlarmAudioQueue`/`AlarmQueueDecision`, validação de volume, recorrência/DST, IDs determinísticos/UUID v7 e relógio monotônico |
| `klok-application` | Casos de uso e portas/interfaces | Portas `Clock`, `SchedulerPort`, `MediaScanner`, `AudioOutput`/`AudioPlaybackHandle` e repositories assíncronos (`AlarmRepository`, `OccurrenceRepository`, `SettingsRepository`, `TimerRepository`, `MediaRepository`, `PlaylistRepository`); casos de uso de relógio, agendamento, disparo idempotente, scan incremental, busca, disponibilidade, relink, playlists, `AudioEngine`, `AlarmAudioService` e `PreviewMedia`; `FakeClock`/fakes de teste incluindo `FakeAudioOutput` |
| `klok-infrastructure` | Implementações concretas de portas | `SystemClock`; `SqliteDatabase` (migrations embutidas, integridade, FK/WAL); repositories SQLx de alarmes, ocorrências, configurações, timers, mídia e playlists; `FileSystemMediaScanner` (lofty + SHA-256 em `spawn_blocking`); `RodioAudioOutput` (Rodio/CPAL/Symphonia, fallback embutido e `probe_audio_file`) |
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
- Integração de persistência: `tests/integration/tests/phase2_persistence.rs` (CRUD transacional, FK/cascata, ocorrências, settings, timers, upgrade de schema, banco corrompido).
- Integração de biblioteca de mídia: `tests/integration/tests/phase3_media_library.rs` (scanner real com WAVs gerados, metadados/duração, progresso por job, scan incremental, symlinks, permissões, relink, busca, playlists e upgrade v2→v3).
- Integração do motor de áudio: `tests/integration/tests/phase4_audio_engine.rs` (preview isolado do alarme, stop/volume/fade-in, fila de alarmes simultâneos, fallback embutido, falhas tipadas de dispositivo/decoder, resolução de mídia do alarme e decodificação real de WAV/MP3/FLAC/OGG).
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

## Biblioteca de mídia (Fase 3)

- `klok-domain`: `MediaId`, `PlaylistId`, `ScanJobId` (UUID v7); `MediaFile`/`MediaAvailability`/`MediaMetadata`; `Playlist` com itens ordenados e sem duplicatas.
- Portas em `klok-application`: `MediaScanner` (`discover`, `probe`, `check_availability`), `MediaRepository` (CRUD, busca, remoção apenas de referência) e `PlaylistRepository` (save transacional dos itens).
- Casos de uso: `ScanMediaLibrary` (importação/scan incremental com `ScanProgress` por `ScanJobId`, callback de progresso, detecção de ausentes sem remover referências), `SearchMedia`, `RefreshMediaAvailability`, `RelinkMedia` e `PlaylistService`.
- `FileSystemMediaScanner` em `klok-infrastructure`: formatos WAV/MP3/FLAC/OGG, `lofty` para metadados/duração, SHA-256 em streaming, caminhos canônicos, erros tipados de permissão/ausência, symlinks não seguidos por padrão (com proteção contra loops quando habilitados) e trabalho bloqueante em `tokio::task::spawn_blocking` — ver ADR-014.
- `SqliteMediaRepository` e `SqlitePlaylistRepository` persistem em `media_files`/`playlists`/`playlist_items`; operações nunca apagam, movem ou renomeiam arquivos originais.
- Ainda não há IPC/Tauri nem UI para a biblioteca (Fase 6); o áudio do alarme já usa as referências da biblioteca via `AlarmAudioService`.

## Motor de áudio (Fase 4)

- Stack: `rodio` 0.23 com CPAL como backend de saída e Symphonia para decodificação, com features explícitas `playback`, `wav`, `mp3`, `flac` e `vorbis`. Formatos suportados confirmados por probe real: `wav`, `mp3`, `flac` e `ogg` (Vorbis).
- `klok-domain::AlarmAudioQueue` concentra a política pura de alarmes simultâneos: no máximo um alarme audível, fila FIFO para os demais, requisições duplicadas idempotentes e promoção do próximo ao parar o ativo. Volumes são validados em `0.0..=1.0`.
- `klok-application::AudioEngine` coordena sessões sobre a porta `AudioOutput`:
  - preview é sessão única e independente do alarme; iniciar/parar preview nunca silencia o alarme ativo;
  - volume efetivo é `volume da sessão × volume master`, com volume por sessão e master ajustáveis;
  - alarme usa `AlarmAudioService` para resolver `alarm.sound_id` em `MediaRepository`; som ausente/inválido ou arquivo removido/ilegível/decodificável usa o WAV embutido e expõe `using_fallback` + `fallback_reason`;
  - falha de dispositivo (`AudioDeviceUnavailable`) não aciona fallback e é propagada; falha do próprio fallback também é propagada; falhas de início não deixam sessão fantasma;
  - promoção que falha mantém o alarme na cabeça da fila para nova tentativa.
- `klok-infrastructure::RodioAudioOutput` abre um `MixerDeviceSink` compartilhado de forma lazy, cria um `Player` independente por sessão (stop/volume isolados), decodifica em streaming com `build`/`build_looped`, aplica fade-in por fora do decoder em loop e executa trabalho bloqueante de dispositivo/decoder em `tokio::task::spawn_blocking`. Um callback de erro de stream descarta o sink para reabertura na próxima reprodução.
- O som de fallback é um WAV livre de direitos gerado proceduralmente e embutido no binário em `crates/infrastructure/assets/fallback-alarm.wav`. A política completa de alarmes simultâneos/fallback está em [ADR-015](ADR/ADR-015-politica-audio-alarmes.md).
- Ainda não há IPC/Tauri nem UI para controlar o áudio (Fase 6), seleção persistente de dispositivo de saída ou integração com o scheduler (Fase 5). A saída usa o dispositivo padrão do sistema; a lista de dispositivos já é exposta pela porta.

## Próximos passos técnicos (Fase 5)

1. Implementar o scheduler desktop com contrato de registro/cancelamento/reconciliação e fallback de processo.
2. Criar adaptadores Windows e Linux (autostart/tray/systemd quando disponível), incluindo o protótipo de wake e a validação do ADR-012.
3. Integrar o disparo de ocorrências ao `AlarmAudioService` e o headless `--ring`.
4. Reconciliar ocorrências e sessões após boot/login/resume/mudança de hora/timezone.
