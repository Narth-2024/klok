# Testes

- Testes unitários ficam junto de cada crate Rust (`crates/*/src`).
- Testes de integração de caso de uso ficam em `crates/*/tests`.
- `tests/integration/` é o crate `klok-integration-tests`, com testes que atravessam domínio, aplicação e adaptadores: `first_milestone.rs` (Fase 1), `phase2_persistence.rs` (SQLite/SQLx, transações, upgrade e corrupção) e `phase3_media_library.rs` (scanner real com WAVs gerados no teste, progresso incremental, symlinks, permissões, relink, busca e playlists).
- `tests/fixtures/` guardará fixtures pequenas e livres de direitos autorais para áudio e bancos de teste nas próximas fases.
