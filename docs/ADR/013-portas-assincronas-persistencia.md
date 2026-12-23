# ADR-013 — Portas de persistência assíncronas com SQLx/Tokio

- **Status:** Aceita
- **Data:** 2026-12-23

## Contexto

A Fase 2 adota SQLx para acessar SQLite local. SQLx é assíncrono e o shell Tauri 2 já roda sobre Tokio. As portas de repositório criadas na Fase 1 eram síncronas (`OccurrenceRepository`), o que exigiria bloquear uma thread ou criar um runtime intermediário para usar SQLx sem alterar o contrato.

## Decisão

- Portas de persistência (`AlarmRepository`, `OccurrenceRepository`, `SettingsRepository`, `TimerRepository`) usam `async-trait` com métodos assíncronos, mantendo `Send + Sync`.
- Casos de uso que dependem de persistência (`ScheduleNextOccurrence`, `FireOccurrence`) tornam-se assíncronos.
- `Clock` e `SchedulerPort` permanecem síncronos nesta fase; poderão evoluir quando os adaptadores nativos de scheduler exigirem.
- A infraestrutura usa `sqlx` 0.8 com features `runtime-tokio` + `sqlite` + `migrate` + `macros`, migrations embutidas via `sqlx::migrate!` e pool `SqlitePool`.

## Consequências

- O acesso ao banco não bloqueia a thread da UI e acompanha o runtime do Tauri.
- Testes de integração usam `#[tokio::test]`; os fakes em memória continuam determinísticos.
- O domínio permanece sem dependência de SQLx/Tokio.
- Portas assíncronas exigem cuidado com guards de `Mutex` em fakes (não manter lock através de `.await`).
