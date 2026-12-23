# ADR-005 — Áudio local com Rodio/CPAL/Symphonia

- **Status:** Aceita — implementada na Fase 4
- **Data:** 2026-12-23

## Contexto

O alarme deve tocar arquivos locais escolhidos pelo usuário, com volume por alarme, fade-in e fallback quando o arquivo falha. A biblioteca de músicas precisa indexar metadados e pré-escutar sem bloquear a interface.

## Decisão

- Usar `rodio` 0.23 como camada de reprodução, com features explícitas `playback`, `wav`, `mp3`, `flac` e `vorbis` (sem features padrão). O CPAL é usado através do backend do próprio Rodio; não foi necessária uma camada direta sobre CPAL nesta fase.
- Confirmar os formatos suportados com arquivos reais: **WAV, MP3, FLAC e OGG/Vorbis**. O scanner da biblioteca e o motor de áudio compartilham a mesma lista (`SUPPORTED_AUDIO_FORMATS`); outros contêineres/codecs são reportados como não suportados.
- Decodificar em streaming com `Decoder` do Rodio (Symphonia por baixo), usando `build` para prévia e `build_looped` para alarme, sem carregar o arquivo inteiro em memória.
- Compartilhar um único `MixerDeviceSink` aberto de forma lazy e criar um `Player` independente por sessão. Stop e volume de uma sessão não afetam as demais; o fade-in é aplicado fora do decoder em loop para ocorrer apenas no início da reprodução.
- Validar volume em `0.0..=1.0` e compor o volume efetivo como `volume da sessão × volume master`; o master é aplicado também aos alarmes enfileirados quando forem promovidos.
- Executar abertura de dispositivo, decodificação e enumeração em `tokio::task::spawn_blocking`; erros são convertidos em `AppError::AudioDeviceUnavailable`, `AppError::AudioDecoder` ou `AppError::AudioPlayback`.
- Manter preview e alarme como sessões separadas: a prévia é única, substitui/para apenas a si mesma e nunca silencia um alarme ativo.
- Adotar um alarme audível por vez com fila FIFO e fallback embutido; a política detalhada, incluindo falhas de dispositivo/decoder e promoção, está no [ADR-015](015-politica-audio-alarmes.md).
- Embutir som de fallback livre de direitos no binário para o caso de o arquivo configurado sumir ou não decodificar.

## Consequências

- Adapter de áudio isolado atrás de `AudioOutput`; domínio e aplicação não dependem de Rodio, CPAL ou Symphonia.
- Testes de dispositivo desconectado, decoder inválido e arquivo removido são obrigatórios e usam backend falso; a decodificação real dos quatro formatos é coberta por fixtures em `tests/fixtures/audio/`.
- A reprodução em hardware físico e a compilação Windows ficam cobertas pela matriz manual e pelo CI, respectivamente.
- Licenças de codecs precisam ser revisadas antes de distribuir builds.
