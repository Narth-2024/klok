# ADR-014 — Indexação de mídia local com lofty e trabalho fora da UI

- **Status:** Aceita — implementada na Fase 3
- **Data:** 2026-12-23

## Contexto

A Fase 3 precisa importar arquivos e pastas de áudio locais, extrair metadados e duração dos formatos alvo (WAV, MP3, FLAC e OGG/Vorbis), detectar arquivos ausentes, permitir relink e fazer scan incremental com progresso por job. O catálogo de mídia também deve distinguir o mesmo arquivo movido/renomeado, não seguir symlinks recursivamente sem escolha explícita e nunca apagar, mover ou renomear arquivos originais. Toda operação de leitura pode ser lenta em bibliotecas grandes e não pode bloquear a UI/Tauri.

O ADR-005 cobre a reprodução de áudio (Rodio/CPAL/Symphonia) na Fase 4; a indexação da biblioteca é uma decisão separada desta fase.

## Decisão

- Usar `lofty` 0.26 para ler formato, tags (título, artista, álbum) e propriedades/duração sem decodificar o áudio inteiro. Quando não há título na tag, usar o nome do arquivo como fallback de exibição.
- Calcular `fingerprint` como SHA-256 do conteúdo em streaming (buffer de 64 KiB), permitindo reconhecer o mesmo arquivo após relink sem carregá-lo inteiro em memória.
- Executar descoberta de diretórios, probe de metadados, fingerprint e checagem de disponibilidade dentro de `tokio::task::spawn_blocking`. O contrato de porta é assíncrono (`MediaScanner`) e o progresso é emitido por callback síncrono com `ScanJobId` e fase (`Discovering`, `Probing`, `Completed`), que o shell Tauri poderá encaminhar como evento `media:scan-progress`.
- Persistir em `media_files` o caminho canônico (`std::fs::canonicalize`, único), tamanho e mtime UTC; o scan incremental pula arquivos cujo tamanho + mtime não mudaram e que já estão `available`, e reprocessa os demais.
- Política de symlinks: o root escolhido explicitamente pelo usuário é canonicalizado, mas symlinks encontrados na travessia não são seguidos por padrão; quando `follow_symlinks` é verdadeiro, seguir com conjunto de diretórios canônicos visitados para evitar loops, deduplicando arquivos pelo caminho canônico.
- Diretórios aninhados ilegíveis marcam o root como incompleto e não disparam detecção de ausentes; erros de permissão no root ou em arquivo retornam/registram `unreadable`/`PermissionDenied` de forma tipada.
- Arquivo ausente nunca remove a linha: `availability` passa a `missing`; relink valida o novo caminho e atualiza apenas a referência no banco. Remover mídia/playlist remove apenas referências do Klok.
- Criar migration `0003_media_scan_metadata.sql` para os novos campos e índices, e consultar `PRAGMA schema_version` após migrations para evitar metadados de coluna obsoletos no driver SQLx/SQLite.

## Consequências

- O domínio e a aplicação não dependem de `lofty`, Tokio ou filesystem; testes usam o scanner real com WAVs gerados em `tempdir` e relógio falso.
- A biblioteca armazena apenas metadados e fingerprints, nunca bytes de áudio.
- O scan é incremental e observável por job, mas ainda não há IPC/UI nem reprodução; essas integrações entram nas Fases 4 e 6.
- O formato suportado é definido pela extensão (`wav`, `mp3`, `flac`, `ogg`/`oga`) e validado pelo parser do `lofty`; arquivos inválidos/ilegíveis contam como falha sem derrubar o job.
- O fingerprint SHA-256 é calculado para novos arquivos ou arquivos alterados; arquivos inalterados não são relidos.
