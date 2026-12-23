# Testes

- Testes unitários ficam junto de cada crate Rust (`crates/*/src`).
- Testes de integração de caso de uso ficam em `crates/*/tests`.
- `tests/integration/` é o crate `klok-integration-tests`, com testes que atravessam domínio, aplicação e adaptadores: `first_milestone.rs` (Fase 1), `phase2_persistence.rs` (SQLite/SQLx, transações, upgrade e corrupção), `phase3_media_library.rs` (scanner real com WAVs gerados no teste, progresso incremental, symlinks, permissões, relink, busca e playlists) e `phase4_audio_engine.rs` (motor de áudio com backend falso, fila de alarmes, fallback, falhas tipadas e decodificação real de WAV/MP3/FLAC/OGG).
- `tests/fixtures/` contém fixtures pequenas e livres de direitos autorais: `audio/tone.{wav,mp3,flac,ogg}` para o probe de codecs da Fase 4. Fixtures de banco e de plataforma podem ser adicionadas nas próximas fases.
