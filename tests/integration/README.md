# Testes de integração

Este crate (`klok-integration-tests`) reúne testes que atravessam domínio, aplicação e adaptadores.

- `tests/first_milestone.rs` — primeiro marco verificável do roadmap: cria um alarme recorrente, calcula a próxima ocorrência com `FakeClock`, persiste antes de agendar e comprova que a mesma ocorrência não pode ser disparada duas vezes.
- `tests/phase2_persistence.rs` — persistência SQLite/SQLx: CRUD transacional de alarmes e dias, rollback, FK/cascata, ocorrências idempotentes (incluindo DST), settings JSON, timer snapshots, upgrade de schema preservando dados, reabertura e banco corrompido.
- `tests/phase3_media_library.rs` — biblioteca de mídia: scanner real em WAVs gerados no teste (metadados/duração), progresso por job, scan incremental (inalterado/modificado/ausente/retornado), symlinks sem loop, permissões, relink sem tocar nos arquivos, busca com escape de `LIKE`, playlists transacionais e upgrade v2→v3.

Testes com adaptadores reais de áudio e scheduler nativo entram nas fases seguintes.
