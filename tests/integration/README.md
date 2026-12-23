# Testes de integração

Este crate (`klok-integration-tests`) reúne testes que atravessam domínio, aplicação e adaptadores.

- `tests/first_milestone.rs` — primeiro marco verificável do roadmap: cria um alarme recorrente, calcula a próxima ocorrência com `FakeClock`, persiste antes de agendar e comprova que a mesma ocorrência não pode ser disparada duas vezes.
- `tests/phase2_persistence.rs` — persistência SQLite/SQLx: CRUD transacional de alarmes e dias, rollback, FK/cascata, ocorrências idempotentes (incluindo DST), settings JSON, timer snapshots, upgrade de schema preservando dados, reabertura e banco corrompido.
- `tests/phase3_media_library.rs` — biblioteca de mídia: scanner real em WAVs gerados no teste (metadados/duração), progresso por job, scan incremental (inalterado/modificado/ausente/retornado), symlinks sem loop, permissões, relink sem tocar nos arquivos, busca com escape de `LIKE`, playlists transacionais e upgrade v2→v3.

- `tests/phase4_audio_engine.rs` — motor de áudio: preview isolado do alarme, stop/volume/fade-in, fila FIFO de alarmes simultâneos com promoção e retry, fallback embutido com `FallbackReason`, falhas tipadas de dispositivo/decoder/fallback, resolução de mídia do alarme e preview, decodificação real de WAV/MP3/FLAC/OGG e fallback, e erros tipados do adaptador Rodio sem dispositivo. A reprodução em hardware físico não roda no CI local; o probe cobre decodificação e o adaptador é validado em erros determinísticos.

Testes com scheduler nativo e reprodução em dispositivo físico entram nas fases seguintes e na matriz manual.
Fixtures pequenas e livres de direitos autorais de áudio ficam em `tests/fixtures/audio/` (`tone.wav`, `tone.mp3`, `tone.flac`, `tone.ogg`).
