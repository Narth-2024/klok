# Testes

- Testes unitários ficam junto de cada crate Rust (`crates/*/src`).
- Testes de integração de caso de uso ficam em `crates/*/tests`.
- `tests/integration/` é o crate `klok-integration-tests`, com testes que atravessam domínio, aplicação e adaptadores: `first_milestone.rs` (Fase 1) e `phase2_persistence.rs` (SQLite/SQLx, transações, upgrade e corrupção).
- `tests/fixtures/` guardará fixtures pequenas e livres de direitos autorais (áudio curto e bancos de teste) a partir da Fase 3/4.
