# Roadmap e status

Sequência recomendada para uma pessoa desenvolvendo e aprendendo partes do stack. Estimativas são intervalos de planejamento, não compromisso de prazo. Não avançar de fase sem cumprir os critérios de saída.

## Fase 0 — Preparação e decisões de projeto (2–4 dias)

- [x] Confirmar nome e identidade visual de trabalho: **Klok** (ADR-007), ícone e shell monocromático inicial.
- [x] Criar repositório Git em `main` com proteção local via hook `.githooks/pre-push`.
- [x] Rust stable (1.100.0), `rustfmt`, `clippy`, Node 26.13.1, pnpm 12.20.0 e `@tauri-apps/cli` 2.13.1 disponíveis.
- [x] Definir versões mínimas: Windows 11 x64; Linux x86_64 (Arch/Manjaro e Ubuntu 24.04+) — ADR-006.
- [x] Escolher pnpm e fixar package manager — ADR-011.
- [x] Criar workspace Cargo, crates base e app Tauri 2 mínimo com React + TypeScript.
- [x] Configurar CI (fmt, clippy, testes Rust, lint/test/build frontend) em Ubuntu + Windows.
- [x] Escrever ADRs iniciais, README e documentação base.

**Critério de saída:** projeto compila em Linux (validado localmente com `cargo test`, `cargo clippy`, build frontend e build do shell Tauri); compilação Windows e primeiro CI verde ficam pendentes do primeiro push ao GitHub. Arquitetura e decisões registradas.

## Fase 1 — Núcleo de domínio (5–10 dias)

- [x] Criar entidades `AlarmSchedule`, `AlarmOccurrence`, `Timer` e `Stopwatch` (`Alarm` inicial já existe).
- [x] Tipos seguros: `LocalTime`, `Weekday`, `AlarmId`, `OccurrenceId`, `TimerId`, `DurationMs` e `MonotonicInstant`.
- [x] Cálculo de próxima ocorrência para alarme único e semanal.
- [x] Política de timezone e DST (ADR-009) com testes de borda (horário inexistente/ambíguo).
- [x] Transições de estado: enabled, scheduled, firing, dismissed, snoozed, missed e cancelled.
- [x] Idempotência por `occurrence_id` determinístico.
- [x] Timer/stopwatch com abstração de relógio injetável.
- [x] `FakeClock`, `SchedulerPort` + fake scheduler e teste do primeiro marco.

**Critério de saída:** regras de domínio cobertas por testes unitários e de integração sem interface, banco ou Tauri. `cargo test --workspace` inclui 37 testes de domínio, 2 de plataforma, 1 de aplicação e o teste de integração do primeiro marco (`tests/integration/tests/first_milestone.rs`).

**Primeiro marco verificável:** um teste automatizado cria um alarme recorrente, calcula corretamente a próxima ocorrência com relógio simulado e demonstra que a mesma ocorrência não pode ser disparada duas vezes.

## Fase 2 — Persistência local (2–4 dias)

- [x] Schema SQLite e migrations versionadas (`migrations/0001_core_schema.sql`, `0002_query_indexes.sql`; detalhes em `DATABASE.md`).
- [x] Repositories SQLx; foreign keys, transações e índices (via `SqliteDatabase::open` e pragmas por conexão).
- [x] CRUD de alarmes, dias de repetição e configurações (`SqliteAlarmRepository`, `SqliteSettingsRepository`).
- [x] Persistir ocorrências e estado de timers quando necessário (`SqliteOccurrenceRepository`, `SqliteTimerRepository`).
- [x] Testar upgrade de schema e recuperação de banco (migrações pendentes v1→v3 com dados preservados, rollback transacional, cascata de FK, banco corrompido tipado e reabertura).

**Critério de saída:** dados sobrevivem ao encerramento; repositories SQLx cobertos por testes de integração em `tests/integration/tests/phase2_persistence.rs`. O banco ainda não está conectado à UI/Tauri — isso entra junto aos casos de uso e telas nas fases seguintes.

## Fase 3 — Biblioteca de mídia (3–6 dias)

- [x] Importação de arquivos/pastas; paths normalizados e permissões (`FileSystemMediaScanner`: caminhos canônicos, leitura somente, erros tipados de permissão/arquivo ausente e política de symlink sem seguir por padrão).
- [x] Metadados e duração; detecção de arquivo ausente e relink (`lofty` 0.26 para WAV/MP3/FLAC/OGG, fingerprint SHA-256, `ScanMediaLibrary`, `RefreshMediaAvailability` e `RelinkMedia`).
- [x] Busca e playlists; scan incremental com progresso por job (`SearchMedia`, `PlaylistService`, `SqliteMediaRepository`, `SqlitePlaylistRepository`, `ScanProgress`/`ScanJobId`; arquivos inalterados são pulados por tamanho + mtime).

**Critério de saída:** biblioteca local importa arquivos/pastas sem bloquear a UI (`spawn_blocking`), extrai metadados/duração, faz busca e playlists, marca arquivos ausentes sem apagá-los, permite relink e emite progresso por job. Coberto em `tests/integration/tests/phase3_media_library.rs`; ainda sem IPC/UI (Fase 6) e sem reprodução de áudio (Fase 4).

## Fase 4 — Audio Engine (4–8 dias)

- [x] Prototipar Rodio/CPAL/Symphonia em Windows e Linux; confirmar formatos suportados (`rodio` 0.23 com CPAL e Symphonia; WAV, MP3, FLAC e OGG/Vorbis validados por decodificação real em Linux; compilação Windows no CI).
- [x] Sessão de reprodução, stop, volume, fade-in; preview separado do alarme (`AudioEngine`, `RodioAudioOutput`, volumes por sessão + master, preview e alarme independentes).
- [x] Política de alarmes simultâneos; falhas de dispositivo/decoder (fila FIFO de alarmes com um alarme audível por vez, fallback embutido com aviso, erros tipados de dispositivo/decoder — ADR-015).

**Critério de saída:** motor de áudio executável com reprodução em streaming, controle de sessão, preview isolado do alarme, política de alarmes simultâneos, fallback embutido e erros tipados cobertos em `tests/integration/tests/phase4_audio_engine.rs`. A decodificação real dos quatro formatos é validada com fixtures em Linux; a compilação Windows e o CI ficam no GitHub Actions, e a reprodução em dispositivo físico (incluindo remoção de dispositivo) permanece na matriz manual. O motor ainda não está ligado ao IPC/Tauri nem à UI (Fases 5–6).

## Fase 5 — Scheduler desktop (6–12 dias)

- [x] `SchedulerPort` e contratos de registro/cancelamento/reconciliação (`list_registered`, `backend`, `capabilities`; caso de uso `ReconcileAlarms` idempotente, persistência antes do efeito externo).
- [x] Scheduler de processo como fallback (`ProcessScheduler` com worker periódico e `take_due`; selecionado quando não há backend nativo e reportado explicitamente).
- [x] Adaptador Windows + autostart/tray (Task Scheduler via `schtasks /Create /XML` com `WakeToRun`, unidade XML testada localmente, autostart HKCU Run, bandeja Tauri; validação física de wake/suspensão na matriz manual).
- [x] Adaptador Linux + autostart/tray/systemd quando disponível (units `systemd --user` com `Persistent=true`, autostart XDG, bandeja Tauri; fallback em processo sem systemd; notificação best-effort via `notify-send`).
- [x] Reconciliação após boot/login/resume/mudança de hora/timezone (passada inicial, detecção de salto de relógio/timezone/offset no runtime Tauri, ocorrências vencidas/firing recuperadas e órfãos removidos).
- [x] Matriz de testes de energia e ciclo de vida (`docs/POWER_LIFECYCLE_MATRIX.md`; testes automatizados de salto de relógio, snooze, boot, órfãos, worker de processo e units systemd; Windows/suspend físico permanece manual).

**Critério de saída:** `ReconcileAlarms`, `RingOccurrence`, `ProcessScheduler`, adaptador systemd e Task Scheduler cobertos por testes em `tests/integration/tests/phase5_scheduler.rs` e testes de `klok-platform`. O shell Tauri integra single-instance, `--ring`, bandeja, autostart e reconciliação; a validação física de suspensão/wake em Windows/Linux permanece na matriz manual documentada no ADR-012 e em `POWER_LIFECYCLE_MATRIX.md`.

## Fase 6 — Interface desktop (7–14 dias)

- [x] Tokens visuais, tipografia, espaçamento e componentes (`styles.css` monocromático escuro com foco visível, responsividade e `prefers-reduced-motion`; primitivas em `components/Ui.tsx`).
- [x] Navegação e dashboard do relógio; lista e editor de alarmes; tela de alarme ativo (`App.tsx`, `ClockPage`, `AlarmsPage`, `AlarmOverlay`; eventos `alarm://ringing`, `alarm://error`, `scheduler://reconciled`).
- [x] Timer e cronômetro; biblioteca e pré-escuta; settings e status de permissões (`TimerPage`, `StopwatchPage`, `LibraryPage`, `SettingsPage`; IPC tipado em `commands.rs`/`dto.rs` e `lib/api.ts`).
- [x] Estados vazios/loading/erro e acessibilidade (skip link, `aria-current`, `role=dialog`/`alertdialog`, foco em modais, labels, toasts de erro, testes Vitest/Testing Library).

**Critério de saída:** `pnpm lint`, `pnpm test` (25 testes: API, formatação, relógio, shell/navegação, overlay, settings, eventos) e `pnpm build` passam; `cargo fmt --check`, `clippy -D warnings` e `cargo test --workspace` passam. O shell Tauri expõe comandos IPC para relógio, alarmes, áudio, biblioteca, playlists, timers, cronômetro, settings e plataforma; timers concluem com alerta sonoro e `timer://completed`; `timer.maxActive` é aplicado no backend. A validação visual/interativa em janela real e a matriz manual permanecem na Fase 7. Detalhes de UI em `docs/UI.md`.

## Fase 7 — Integração, estabilização e release desktop (4–8 dias)

- [x] E2E Playwright/Chromium com mock autocontido do IPC Tauri (8 cenários em `apps/desktop/e2e/app.spec.ts`, integrado ao CI) e roteiro manual em hardware real (`docs/MANUAL_TEST_CHECKLIST.md`).
- [x] Testes de ciclo de vida e consumo de CPU/memória (`scripts/perf-smoke.sh` mede a árvore de processos; linha de base e orçamento em `docs/PERFORMANCE.md`; cobertura automatizada de saltos de relógio/suspensão/recuperação permanece em `phase5_scheduler.rs`).
- [x] Instaladores, ícones, metadados, exportação/importação, changelog e release 1.0 (`CHANGELOG.md`, `docs/RELEASE.md`, `.github/workflows/release.yml`, `tauri.conf.json` com NSIS/`.deb`/AppImage/pacman, backup JSON versionado com validação e transação, UI de confirmação e testes).
- [ ] Validação física em hardware real (instalação/upgrade em Windows 11 e Linux limpos, áudio/dispositivo físico, bandeja, autostart, wake/suspensão). O roteiro está pronto; os pacotes 1.0.0 são gerados sem assinatura de código e a tag `v1.0.0` ainda não foi publicada.

**Critério de saída:** automação e artefatos de release prontos e verificados localmente/CI; a publicação da tag `v1.0.0` e a matriz física em hardware real são o portão final humano.

## Fase 8 — Android (7–15+ dias) — bloqueada neste ambiente

- [ ] Tauri 2 mobile, layout para telas pequenas.
- [ ] Bridge Kotlin `AlarmManager`, permissão de alarmes exatos, boot receiver.
- [ ] Notificação/áudio em segundo plano; testes Doze/fabricantes/reboot; build de teste.

**Bloqueio atual:** não há Android SDK/NDK, `adb`, `sdkmanager`, `gradle`, `JAVA_HOME` configurado nem `rustup` com targets Android (`aarch64-linux-android`, etc.) nesta máquina; apenas `java` do sistema está presente. Sem essas ferramentas não é possível compilar nem validar o app Android. O escopo planejado permanece em `apps/android/README.md` e `docs/PLATFORM_BEHAVIOR.md`.

## Backlog inicial

| ID | Item | Prioridade | Status |
|---|---|---|---|
| CW-001 | Workspace Rust e build desktop mínimo | P0 | Concluído (Fase 0) |
| CW-002 | Entidades e regras de alarme | P0 | Concluído (Fase 1) |
| CW-003 | Cálculo de recorrência/timezone/DST | P0 | Concluído (Fase 1) |
| CW-004 | SQLite + migrations + repositories | P0 | Concluído (Fase 2) |
| CW-005 | CRUD de alarmes persistido | P0 | Concluído (Fases 2 e 6: SQLite + IPC/UI) |
| CW-006 | Scheduler port + fallback ativo | P0 | Concluído (Fase 5) |
| CW-007 | Áudio local e parar reprodução | P0 | Concluído (Fases 4 e 6: motor + IPC/UI) |
| CW-008 | Vincular áudio ao alarme | P0 | Concluído (Fases 4–6: resolução via biblioteca, fallback, preview e seleção na UI) |
| CW-009 | Snooze/dismiss/idempotência | P0 | Concluído (Fases 1–6: domínio, SQLite, áudio, scheduler e tela de alarme ativo) |
| CW-010 | Adaptadores Windows/Linux | P0 | Concluído (Fase 5; validação física Windows/wake na matriz manual) |
| CW-011 | UI relógio e alarmes | P0 | Concluído (Fase 6) |
| CW-012 | Timer e cronômetro | P1 | Concluído (Fases 1 e 6) |
| CW-013 | Biblioteca e playlists | P1 | Concluído (Fases 3, 4 e 6: scanner, áudio, IPC/UI e pré-escuta) |
| CW-014 | Tray/autostart/notificações | P1 | Concluído (Fase 5; bandeja/autostart e notificação Linux best-effort) |
| CW-015 | Exportação/importação | P1 | Concluído (Fase 7: backup JSON versionado, validação, transação atômica, UI e testes) |
| CW-016 | Instaladores e release | P0 | Concluído em código/workflow (Fase 7); tag `v1.0.0` e validação física em hardware pendentes |
| CW-017 | Android AlarmManager bridge | P2 | Bloqueado (Fase 8 sem Android SDK/NDK/targets) |
| CW-018 | Android áudio e notificações | P2 | Bloqueado (Fase 8 sem Android SDK/NDK/targets) |

## Releases planejados

| Release | Conteúdo |
|---|---|
| 0.1.0 — Core prototype | Domínio, relógio, recorrência e testes |
| 0.2.0 — Persistence | SQLite, CRUD e migrations |
| 0.3.0 — Audio | Biblioteca inicial e reprodução local |
| 0.4.0 — Scheduler | Agendamento Windows/Linux e reconciliação |
| 0.5.0 — Desktop UI | Relógio, alarmes, timer e biblioteca na UI |
| 0.9.0 — Beta | Instaladores, logs, testes e documentação |
| 1.0.0 — Desktop stable | Implementado (Linux + Windows; backup, E2E, instaladores, changelog e workflow de release). Publicação da tag e validação física de hardware pendentes |
| 1.1+ — Android | Port mobile e adaptadores nativos (bloqueado neste ambiente sem SDK/NDK Android) |
