# ADR-015 — Política de alarmes simultâneos, preview e fallback de áudio

- **Status:** Aceita — implementada na Fase 4
- **Data:** 2026-12-23

## Contexto

Dois ou mais alarmes podem disparar no mesmo instante ou enquanto outro ainda toca. O motor também precisa lidar com pré-escuta da biblioteca sem interromper um alarme, com arquivos removidos/corrompidos e com dispositivo de saída indisponível. Essas decisões determinam o comportamento observável pelo scheduler (Fase 5), pelo IPC e pela UI (Fase 6).

## Decisão

- **Um alarme audível por vez, fila FIFO.** `AlarmAudioQueue` no domínio guarda um `active` e uma fila de ocorrências pendentes. A primeira ocorrência inicia; as demais são enfileiradas na ordem de chegada em vez de mixadas ou descartadas. Requisições repetidas para a ocorrência ativa ou já enfileirada são idempotentes (`AlreadyActive`/`AlreadyQueued`).
- **Promoção ao parar.** Parar o alarme ativo promove a cabeça da fila com sua própria fonte, volume e fade-in. Parar uma ocorrência enfileirada remove apenas ela; ocorrência desconhecida retorna `NotFound`. `stop_all_alarms` encerra ativo e fila.
- **Falha de promoção não perde o alarme.** Se o próximo alarme não puder iniciar (por exemplo, dispositivo indisponível), ele volta para a cabeça da fila e o erro tipado é retornado; a próxima chamada de início tenta promover a cabeça antes de aceitar novo trabalho, sem duplicar entradas.
- **Preview é sessão única e independente.** Iniciar uma nova prévia só para a anterior depois que a nova iniciou com sucesso; se a nova falhar, a prévia anterior e o alarme ativo permanecem intactos. Parar a prévia nunca silencia o alarme, e parar o alarme nunca silencia a prévia. A prévia é reproduzida uma vez (`looped: false`); alarmes tocam em loop.
- **Volumes.** Volume de sessão e volume master ficam em `0.0..=1.0`; o volume efetivo é `sessão × master`. Ajustar o master reaplica imediatamente ao preview e ao alarme ativo; alarmes enfileirados usam o master vigente quando promovidos.
- **Resolução do som do alarme.** `AlarmAudioService` resolve `alarm.sound_id` contra `MediaRepository`. Sem som configurado, ID inválido, mídia inexistente ou marcada como não disponível, o alarme usa o fallback embutido com `FallbackReason::MissingSource`.
- **Fallback apenas para fonte.** Se o arquivo configurado falhar ao abrir (ausente/sem permissão) ou ao decodificar (formato não suportado/corrompido), o motor tenta o som embutido com o mesmo volume/fade-in e marca `using_fallback` com `MissingSource` ou `InvalidSource`. Falha de dispositivo (`AudioDeviceUnavailable`) não aciona fallback. Se o próprio fallback falhar, o erro é propagado. Inícios que falham não deixam alarme ativo fantasma.
- **Preview não usa fallback.** `PreviewMedia` reporta o erro real de mídia ausente/ilegível/inexistente para a UI da biblioteca.
- **Som de fallback.** WAV livre de direitos gerado proceduralmente para o Klok, embutido no binário em `crates/infrastructure/assets/fallback-alarm.wav`; não depende de arquivo externo nem de rede.
- **Backend de saída.** `RodioAudioOutput` usa um único `MixerDeviceSink` compartilhado e um `Player` por sessão; um erro de stream descarta o sink para reabertura na próxima reprodução.

## Consequências

- A política é testável sem hardware: `AlarmAudioQueue` é domínio puro e o motor usa `FakeAudioOutput`.
- Não há mixagem simultânea de alarmes nesta fase; o usuário ouve e dispensa um alarme por vez, na ordem de disparo.
- O estado ativo/fila vive em memória no processo; persistência/reconciliação de ocorrências e retomada após reinício pertencem ao scheduler da Fase 5.
- A UI deve exibir o aviso de fallback e o motivo, além de permitir parar/ajustar somente a sessão desejada (Fase 6).
- A lista de dispositivos é exposta pela porta, mas a seleção persistente de saída fica para a integração de settings/UI.
