# Fixtures de teste

Arquivos pequenos e livres de direitos autorais usados pelos testes de integração.

## Áudio (`audio/`)

Sinal senoidal de 440 Hz, 0,25 s, mono, 22.050 Hz, gerado localmente para validar o probe de decodificação da Fase 4:

- `audio/tone.wav` — PCM 16-bit WAV
- `audio/tone.mp3` — MP3 64 kbps
- `audio/tone.flac` — FLAC sem perdas
- `audio/tone.ogg` — OGG/Vorbis

O som de fallback embutido no binário (também usado pelo alerta do timer) é outro arquivo, gerado proceduralmente por `scripts/generate-fallback-sound.py` e mantido em `crates/infrastructure/assets/fallback-alarm.wav`: chime estéreo de 2,6 s, PCM 16-bit, 44.100 Hz, com arpejo em ré maior, cauda de reverb curta e loop sem cliques.
