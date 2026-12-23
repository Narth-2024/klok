# Registro de decisões arquiteturais (ADRs)

| ADR | Título | Status |
|---|---|---|
| [ADR-001](001-linguagem-rust.md) | Rust como linguagem principal do núcleo | Aceita |
| [ADR-002](002-tauri-2-desktop.md) | Tauri 2 como shell desktop | Aceita |
| [ADR-003](003-react-typescript-vite.md) | React + TypeScript + Vite na interface | Aceita |
| [ADR-004](004-sqlite-sqlx.md) | SQLite + SQLx para persistência local | Aceita (Fase 2) |
| [ADR-005](005-audio-local.md) | Áudio local com Rodio/CPAL/Symphonia | Aceita (Fase 4) |
| [ADR-006](006-plataformas-alvo.md) | Plataformas e versões alvo | Aceita |
| [ADR-007](007-nome-klok.md) | Nome e identidade: Klok | Aceita |
| [ADR-008](008-arquitetura-hexagonal.md) | Arquitetura hexagonal e crates iniciais | Aceita |
| [ADR-009](009-estrategia-de-tempo.md) | Estratégia de tempo, timezone e DST | Aceita |
| [ADR-010](010-identificadores-uuid-v7.md) | Identificadores UUID v7 | Aceita |
| [ADR-011](011-pnpm-toolchain.md) | pnpm fixado e estratégia de toolchain | Aceita |
| [ADR-012](012-modelo-processo-ring.md) | Modelo de processo e modo headless `--ring` | Proposta (validar na Fase 5) |
| [ADR-013](013-portas-assincronas-persistencia.md) | Portas de persistência assíncronas com SQLx/Tokio | Aceita |
| [ADR-014](014-indexacao-midia-local.md) | Indexação de mídia local com lofty e trabalho fora da UI | Aceita (Fase 3) |
| [ADR-015](015-politica-audio-alarmes.md) | Política de alarmes simultâneos, preview e fallback de áudio | Aceita (Fase 4) |

## Convenção

- ADRs numerados sequencialmente, sem reutilizar números.
- Decisões aceitas não são reescritas: quando mudarem, crie um novo ADR e marque o anterior como substituído.
- Toda decisão que altere arquitetura, contrato IPC, schema ou política de plataforma precisa de ADR.
