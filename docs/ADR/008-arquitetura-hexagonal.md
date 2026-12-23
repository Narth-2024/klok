# ADR-008 — Arquitetura hexagonal e crates iniciais

- **Status:** Aceita
- **Data:** 2026-12-23

## Contexto

O roadmap original propunha muitos crates (`clock`, `alarm`, `timer`, `audio`, `media`, `storage`, `platform`). A análise crítica da v1.1 recomendou começar com 4 crates e dividir apenas quando houver necessidade, reduzindo atrito para uma pessoa mantendo o projeto.

## Decisão

Usar arquitetura hexagonal (ports and adapters) com quatro crates de núcleo e um shell Tauri:

| Crate | Responsabilidade | Pode depender de |
|---|---|---|
| `klok-domain` | Entidades, value objects, regras puras, erros de domínio | Bibliotecas Rust puras (`chrono`, `chrono-tz`, `serde`, `thiserror`, `uuid`) |
| `klok-application` | Casos de uso e portas (interfaces) | `klok-domain`, `chrono` |
| `klok-infrastructure` | Implementações de persistência, relógio, áudio, mídia e logging | `klok-application`, `klok-domain` |
| `klok-platform` | Traits e adaptadores nativos por SO | portas de `klok-application` |
| `klok-tauri` (`apps/desktop/src-tauri`) | Composição, comandos, eventos, DTOs IPC | todos os adaptadores necessários + Tauri |

Regras:

- `klok-domain` não importa Tauri, React, SQLx, Rodio nem tipos específicos de Windows/Linux.
- `klok-application` depende de traits, nunca de implementações concretas.
- DTOs de IPC não são entidades de domínio; comandos Tauri validam entrada, chamam casos de uso e convertem erros.
- Operações longas (scan de pasta, metadados, importação) rodam fora da thread da UI.
- Divisões futuras (`klok-alarm`, `klok-audio`, `klok-storage`, etc.) só acontecem quando um crate ganhar tamanho ou necessidade real de independência.

## Situação atual (Fase 0)

- `klok-domain`: `AlarmId` (UUID v7), `Weekday`, `LocalTime`, `Recurrence`, `Alarm` com validações e testes.
- `klok-application`: porta `Clock`, caso de uso `GetClockSnapshot`.
- `klok-infrastructure`: `SystemClock` (relógio do SO + timezone IANA).
- `klok-platform`: detecção básica de SO/arquitetura; adaptadores nativos virão na Fase 5.
- `klok-tauri`: comando `clock_get_current` + UI React consumindo o snapshot.

## Consequências

- O domínio pode ser testado sem interface, banco ou Tauri.
- Novos adaptadores implementam portas existentes sem alterar regras de negócio.
- O próximo incremento (Fase 1) adiciona cálculo de próxima ocorrência, política DST e abstração de scheduler com fakes.
