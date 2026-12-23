# ADR-001 — Rust como linguagem principal do núcleo

- **Status:** Aceita
- **Data:** 2026-12-23

## Contexto

O produto depende de cálculo correto de tempo civil, timezone, DST, timers e reprodução de áudio local em Windows e Linux. O núcleo precisa ser testável sem interface, banco ou APIs de sistema operacional e seguro contra condições de corrida e corrupção de memória.

## Decisão

Usar Rust em todo o núcleo de domínio, casos de uso, persistência e adaptadores nativos. O frontend TypeScript apenas apresenta estado e solicita operações por IPC. O workspace usa `edition = "2024"`, `rust-version = "1.92"` (mínimo exigido pelo Tauri 2.13) e `unsafe_code = "forbid"` em todos os crates.

## Consequências

- Domínio testável com `cargo test` e relógio simulado, sem sleeps reais.
- Ecossistema maduro para tempo (`chrono`, `chrono-tz`) e áudio (`rodio`, `cpal`, `symphonia`) está disponível.
- Curva de aprendizado maior e builds mais lentos; o CI compila em matriz Ubuntu + Windows.
- Toda lógica de negócio deve permanecer independente de Tauri e de APIs específicas de SO.
