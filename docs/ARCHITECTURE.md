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
| `klok-application` | Casos de uso e portas/interfaces | Portas `Clock`, `SchedulerPort`, `MediaScanner`, `AudioOutput`/`AudioPlaybackHandle` e repositories assíncronos (`AlarmRepository`, `OccurrenceRepository`, `SettingsRepository`, `TimerRepository`, `MediaRepository`, `PlaylistRepository`, `BackupRepository`); casos de uso de relógio, agendamento, disparo idempotente, scan incremental, busca, disponibilidade, relink, playlists, `AudioEngine`, `AlarmAudioService`, `PreviewMedia`, `BackupService` (exportar/validar/importar) e defaults/validação de settings; `FakeClock`/fakes de teste incluindo `FakeAudioOutput` |
| `klok-infrastructure` | Implementações concretas de portas | `SystemClock`; `SqliteDatabase` (migrations embutidas, integridade, FK/WAL); repositories SQLx de alarmes, ocorrências, configurações, timers, mídia, playlists e backup transacional (`SqliteBackupRepository`); `FileSystemMediaScanner` (lofty + SHA-256 em `spawn_blocking`); `RodioAudioOutput` (Rodio/CPAL/Symphonia, fallback embutido e `probe_audio_file`) |
| `klok-platform` | Traits e adaptadores específicos de SO | Detecção de SO/arquitetura, `ProcessScheduler` (fallback com worker), `SystemdUserScheduler` (Linux), `WindowsTaskScheduler`, autostart XDG/HKCU Run, notificações `notify-send`, parsing de `--ring` e relatório de capacidades/wake |
| `klok-tauri` | Composição, comandos, eventos, DTOs IPC | `AppState` com DB/repos/áudio/scheduler/stopwatch/monotonic clock/backup, runtime de reconciliação/disparo/timers, single-instance, `--ring`, bandeja, autostart, relatório de plataforma e comandos IPC completos (Fases 6–7, incluindo exportação/importação de backup) |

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

### Implementado (Fases 0–7)

Todos os comandos usam DTOs `camelCase` em `apps/desktop/src-tauri/src/dto.rs` e wrappers tipados em `apps/desktop/src/lib/api.ts`; erros são convertidos para `ApiError { code, category, message }`:

- **Clock:** `clock_get_current` → `ClockDto`.
- **Alarms:** `alarms_list`, `alarm_save`, `alarm_delete`, `alarm_set_enabled`, `alarms_active`, `alarm_dismiss`, `alarm_snooze`, `alarm_test_sound`, `alarm_stop_test_sound` (mutações disparam reconciliação).
- **Audio:** `audio_get_state`, `audio_list_devices`, `audio_preview_media`, `audio_preview_file`, `audio_stop_preview`, `audio_set_master_volume`, `audio_set_alarm_volume`.
- **Media:** `media_list`, `media_import` (emite `media://scan-progress`), `media_refresh_availability`, `media_relink`, `media_delete` (remove apenas referência).
- **Playlists:** `playlists_list`, `playlist_create`, `playlist_rename`, `playlist_delete`, `playlist_add_item`, `playlist_remove_item`, `playlist_reorder`.
- **Timers:** `timers_list`, `timer_create` (respeita `timer.maxActive`), `timer_start`, `timer_pause`, `timer_resume`, `timer_cancel`, `timer_restart`, `timer_stop_alert`, `timer_delete`.
- **Stopwatch:** `stopwatch_get`, `stopwatch_start`, `stopwatch_stop`, `stopwatch_lap`, `stopwatch_reset` (estado monotônico em memória).
- **Settings/System:** `settings_get_all`, `settings_set` (valida e aplica volume master/close-to-tray), `platform_get_status`, `platform_set_autostart`, `scheduler_reconcile`, `window_hide`.
- **Backup (Fase 7):** `backup_export(path)` → `BackupExportDto { path, summary }`; `backup_preview(path)` → `BackupSummaryDto`; `backup_import(path)` → `BackupImportDto { path, summary, scheduler }`. Leitura limitada a 32 MiB; exportação/importação adquirem `operation_lock` e `timer_lock`; importação valida antes de substituir, para áudio de alarmes tocando, reaplica volume master/close-to-tray, reconcilia o scheduler e emite `scheduler://reconciled`.

Eventos emitidos: `alarm://ringing` (occurrence id), `alarm://error` (mensagem), `scheduler://reconciled` (`scheduled`, `cancelled`, `due`, `failures`), `timer://completed` (`{ timerId, audio }`) e `media://scan-progress` (`ScanProgressDto`). O runtime Tauri reconcilia no boot e em saltos de relógio/timezone, dispara ocorrências vencidas a cada 500 ms e conclui timers vencidos, iniciando o alerta sonoro.

### Erros

Categorias: `validation`, `not_found`, `permission_denied`, `unsupported`, `io`, `audio`, `database`, `scheduler`, `internal`. `AppError::Validation` (usado pelo backup e validação de settings) mapeia para `validation`. Erros tipados, sem stack traces ou caminhos sensíveis desnecessários. Operações de scan retornam `job_id` e publicam progresso por evento.

## Segurança Tauri

- Somente capabilities necessárias (`capabilities/default.json` usa `core:default` e `dialog:default` para seleção nativa de arquivos/pastas de áudio e arquivos de backup).
- Validar caminhos no backend; não aceitar shell arbitrário nem permissões amplas de filesystem. O backup valida o caminho escolhido, aceita somente arquivo regular de até 32 MiB e grava somente no destino informado.
- Revisar plugins e dependências antes de cada release.
- CSP restritiva será definida quando a UI passar a carregar conteúdo além do bundle local (hoje `csp: null` é provisório; todo o conteúdo é empacotado localmente).

## Testes

- Unitários Rust: regras de domínio, tempo, DST, recorrência, transições de estado.
- Integração de caso de uso: `crates/*/tests` com relógio/agendador falsos.
- Integração de persistência: `tests/integration/tests/phase2_persistence.rs` (CRUD transacional, FK/cascata, ocorrências, settings, timers, upgrade de schema, banco corrompido).
- Integração de biblioteca de mídia: `tests/integration/tests/phase3_media_library.rs` (scanner real com WAVs gerados, metadados/duração, progresso por job, scan incremental, symlinks, permissões, relink, busca, playlists e upgrade v2→v3).
- Integração do motor de áudio: `tests/integration/tests/phase4_audio_engine.rs` (preview isolado do alarme, stop/volume/fade-in, fila de alarmes simultâneos, fallback embutido, falhas tipadas de dispositivo/decoder, resolução de mídia do alarme e decodificação real de WAV/MP3/FLAC/OGG).
- Integração de backup: `tests/integration/tests/phase7_backup.rs` (round-trip, validação estrita, transação/rollback, dados transitórios excluídos).
- Frontend: Vitest + Testing Library (`api.test.ts`, `format.test.ts`, `time.test.ts`, `ClockFace.test.tsx`, `App.test.tsx` com backend Tauri mockado — navegação, overlay de alarme ativo, settings, backup, eventos e erros; 28 testes).
- E2E: Playwright/Chromium (`apps/desktop/e2e/app.spec.ts`) contra o bundle de produção com mock autocontido de `window.__TAURI_INTERNALS__`, eventos e diálogos; 8 cenários integrados ao CI.
- Desempenho: `scripts/perf-smoke.sh` + linha de base em `docs/PERFORMANCE.md`.
- Plataforma: matriz manual documentada (`docs/MANUAL_TEST_CHECKLIST.md`, `docs/POWER_LIFECYCLE_MATRIX.md` — boot, resume, tray, áudio, permissões, instaladores).

## Persistência local (Fase 2)

- `SqliteDatabase::open(path)` cria o diretório se necessário, abre conexões com `foreign_keys = ON`, WAL, `busy_timeout`, verifica `PRAGMA integrity_check` e aplica as migrations embutidas (`migrations/`).
- Erros de integridade retornam `AppError::DatabaseCorrupted`; falhas de migration retornam `AppError::Migration`; demais falhas retornam `AppError::Database`.
- `SqliteAlarmRepository` salva alarme + `alarm_days` na mesma transação e usa `ON DELETE CASCADE` para dias/ocorrências.
- `SqliteOccurrenceRepository` usa o `occurrence_id` determinístico como chave e respeita `UNIQUE(alarm_id, scheduled_at_utc)`.
- Portas de persistência são assíncronas (`async-trait` + SQLx/Tokio) — ver ADR-013; relógio e scheduler continuam síncronos. `OccurrenceRepository::list_active` alimenta o ticker de disparo sem varrer o histórico inteiro.
- `SqliteTimerRepository` persiste `TimerSnapshot` com tempo restante e metadados UTC, separando o relógio monotônico em memória da durabilidade.

## Biblioteca de mídia (Fase 3)

- `klok-domain`: `MediaId`, `PlaylistId`, `ScanJobId` (UUID v7); `MediaFile`/`MediaAvailability`/`MediaMetadata`; `Playlist` com itens ordenados e sem duplicatas.
- Portas em `klok-application`: `MediaScanner` (`discover`, `probe`, `check_availability`), `MediaRepository` (CRUD, busca, remoção apenas de referência) e `PlaylistRepository` (save transacional dos itens).
- Casos de uso: `ScanMediaLibrary` (importação/scan incremental com `ScanProgress` por `ScanJobId`, callback de progresso, detecção de ausentes sem remover referências), `SearchMedia`, `RefreshMediaAvailability`, `RelinkMedia` e `PlaylistService`.
- `FileSystemMediaScanner` em `klok-infrastructure`: formatos WAV/MP3/FLAC/OGG, `lofty` para metadados/duração, SHA-256 em streaming, caminhos canônicos, erros tipados de permissão/ausência, symlinks não seguidos por padrão (com proteção contra loops quando habilitados) e trabalho bloqueante em `tokio::task::spawn_blocking` — ver ADR-014.
- `SqliteMediaRepository` e `SqlitePlaylistRepository` persistem em `media_files`/`playlists`/`playlist_items`; operações nunca apagam, movem ou renomeiam arquivos originais.
- IPC/Tauri e UI da biblioteca foram adicionados na Fase 6 (`media_*`, `playlist_*`, `LibraryPage`); o áudio do alarme usa as referências da biblioteca via `AlarmAudioService`.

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
- IPC/Tauri e UI de áudio foram adicionados na Fase 6 (`audio_*`, `alarm_test_sound`, `LibraryPage`, `SettingsPage`). A saída usa o dispositivo padrão do sistema; a lista de dispositivos é exibida nos ajustes, mas a seleção persistente de dispositivo de saída permanece fora do escopo desta fase.

## Scheduler desktop (Fase 5)

- `SchedulerPort` ganhou `list_registered`, `backend` e `capabilities`; `ReconcileAlarms` persiste ocorrências antes de registrar, cancela obsoletas/órfãs, reagenda a próxima ocorrência e retorna vencidas/firing para disparo. É idempotente e tolerante a falhas parciais do scheduler (coletadas em `failures`).
- `ProcessScheduler` (fallback) mantém timers em memória e opcionalmente um worker Tokio; `SystemdUserScheduler` renderiza/gerencia units `systemd --user`; `WindowsTaskScheduler` renderiza XML e usa `schtasks`. A seleção ocorre em `klok_platform::create_scheduler`, com fallback quando o backend nativo não responde.
- `RingOccurrence` valida ocorrência/alarme/horário, persiste `firing` antes do áudio, inicia `AlarmAudioService` e é idempotente. ``klok --ring <id>` e o callback single-instance usam o mesmo caso de uso; o shell Tauri mantém reconciliação inicial, ticker de 500 ms e detecção de salto de relógio/timezone para reconciliar.
- Autostart, bandeja Tauri, notificações best-effort e relatório de capacidades/wake foram implementados; a validação física está em `docs/POWER_LIFECYCLE_MATRIX.md`.

## Interface desktop (Fase 6)

- `App.tsx` mantém o estado global (settings, alarmes, mídia, playlists, áudio, dispositivo, plataforma, alarmes ativos, relógio), registra listeners de eventos, faz refresh após mutações e renderiza o shell com navegação lateral, skip link, topbar, banner de timer concluído, overlay de alarme ativo e toast de erro.
- `lib/api.ts` centraliza DTOs, comandos `invoke`, listeners (`@tauri-apps/api/event`), diálogos nativos (`@tauri-apps/plugin-dialog`) e helpers de settings. `lib/format.ts`/`lib/time.ts` concentram formatação de durações, recorrência, datas e relógio 12/24 h.
- Páginas: `ClockPage` (dashboard, próximo alarme, confiabilidade do scheduler, atalhos), `AlarmsPage` (lista + editor modal com recorrência, som, volume, fade-in e soneca; teste de som), `TimerPage` (presets, múltiplos timers, pausa/retomada/reinício/alerta), `StopwatchPage` (voltas e parciais monotônicas), `LibraryPage` (importação com progresso, busca, pré-escuta, relink, playlists) e `SettingsPage` (relógio, áudio/dispositivos, comportamento, autostart, `timer.maxActive`, status do scheduler e reconciliação).
- `components/Ui.tsx` fornece ícones SVG, botões, toggle, badges, modais com foco/Escape, estados vazios/loading/erro e campos. `styles.css` define tokens monocromáticos escuros, layout responsivo (sidebar horizontal em telas estreitas) e redução de movimento.
- Áudio de alerta de timer: ao concluir, o backend persiste `completed`, inicia o som de fallback com `OccurrenceId` sintético derivado do `TimerId` e emite `timer://completed`; a UI mostra banner com ação "Parar alerta" (`timer_stop_alert`), que silencia o áudio e encerra o estado concluído. Excluir, cancelar, reiniciar ou iniciar um timer também para o áudio e remove o aviso correspondente na UI. O teste de som de alarme usa o mesmo padrão com `alarm_test_sound`/`alarm_stop_test_sound`.
- Acessibilidade: landmarks, `aria-current`, `aria-modal`, `role="alertdialog"` no alarme ativo, `role="alert"`/`role="status"` para erros e avisos, labels explícitos, foco visível e respeito a `prefers-reduced-motion`. Detalhes em `docs/UI.md`.

## Backup e dados (Fase 7)

- `klok-application::backup` define o documento JSON versionado (`format: "klok-backup"`, `version: 1`), valida e reconstrói entidades via `Alarm::restore`/`MediaFile::restore`/`Playlist::restore`, valida settings com `klok_application::settings::validate_setting`, limpa `soundId` órfão e orquestra exportação/importação.
- `BackupRepository::replace_all` (implementado por `SqliteBackupRepository`) substitui alarmes, mídia, playlists e settings em uma única transação com rollback em falha de FK.
- O shell Tauri expõe `backup_export`, `backup_preview` e `backup_import` (limite de 32 MiB, locks, parada de alarmes tocando, reaplicação de volume master/close-to-tray e reconciliação). A UI em **Ajustes → Backup e dados** usa diálogos nativos, mostra preview e exige confirmação antes de substituir dados.
- Áudio original, timers, cronômetro e ocorrências não entram no backup; a restauração é substituição total, não merge.

## Próximos passos técnicos (pós-1.0.0)

1. Publicar a tag `v1.0.0` e validar os artefatos do workflow de release em máquinas limpas (`docs/RELEASE.md`, `docs/MANUAL_TEST_CHECKLIST.md`), incluindo assinatura de código em release futura.
2. Executar e arquivar a matriz física em Windows 11 e Linux (áudio real, bandeja/autostart, wake/suspensão) e o smoke de desempenho de 5 min.
3. Fase 8 (Android): depende de Android SDK/NDK, `adb`/`sdkmanager`, JDK configurado e targets Rust Android — indisponíveis neste ambiente; ver `apps/android/README.md` e `docs/ROADMAP.md`.
