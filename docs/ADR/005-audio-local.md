# ADR-005 — Áudio local com Rodio/CPAL/Symphonia

- **Status:** Planejada — implementação na Fase 4
- **Data:** 2026-12-23

## Contexto

O alarme deve tocar arquivos locais escolhidos pelo usuário, com volume por alarme, fade-in e fallback quando o arquivo falha. A biblioteca de músicas precisa indexar metadados e pré-escutar sem bloquear a interface.

## Decisão

- Usar `rodio` como primeira opção de alto nível; validar formatos, mixers e controle de volume/fade-in antes de fixar a API.
- Usar `cpal` diretamente quando o controle de dispositivo/saída exigir mais do que a abstração do Rodio oferece.
- Usar `symphonia` para decodificação quando os codecs habilitados cobrirem os formatos suportados pela build.
- Alvo inicial de formatos: WAV, MP3, FLAC e OGG/Vorbis, validado por protótipo com arquivos reais; a interface deve exibir os formatos efetivamente suportados.
- Streaming/decodificação incremental, sem carregar arquivos grandes inteiros na memória.
- Separar sessões de pré-escuta e de alarme; parar uma prévia não pode silenciar um alarme ativo.
- Inicialmente, uma sessão de alarme ativa por vez com política de fila/prioridade; decidir sobre mixagem antes do release.
- Embutir som de fallback livre de direitos no binário para o caso de o arquivo configurado sumir.

## Consequências

- Adapter de áudio isolado atrás de porta; troca de biblioteca não contamina domínio.
- Testes de dispositivo desconectado, decoder inválido e arquivo removido são obrigatórios.
- Licenças de codecs precisam ser revisadas antes de distribuir builds.
