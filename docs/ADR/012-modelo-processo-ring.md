# ADR-012 — Modelo de processo e modo headless `--ring`

- **Status:** Aceita (Fase 5) — validação física de wake/suspensão em Windows/Linux permanece manual
- **Data:** 2026-12-23

## Contexto

Um timer em memória não sobrevive ao encerramento do processo, e um agendador nativo pode iniciar um comando no horário do alarme. É preciso decidir como o processo se comporta ao ser iniciado pelo sistema operacional e como evitar disparo duplicado.

## Proposta

- Aplicativo em **instância única** (plugin single-instance).
- O agendador do SO pode iniciar o binário em modo headless: `klok --ring <occurrence_id>`.
- Esse modo valida e registra a ocorrência persistida, reproduz o áudio e só abre a janela quando necessário (por exemplo, para snooze/desligar).
- Antes de qualquer efeito externo, a ocorrência é persistida; restrição `UNIQUE(alarm_id, scheduled_at_utc)` e verificação de estado garantem idempotência.
- O scheduler de processo é fallback quando o agendador nativo não estiver disponível, com estado claramente exibido na interface.
- O protótipo de 3–5 dias em Windows e Linux (agendar, suspender, acordar, tocar) decide se `--ring` e wake por timer de sistema são viáveis e quais permissões são necessárias.

## Validação da Fase 5

- `--ring <occurrence_id>` é interpretado por `klok_platform::parse_launch_mode`; o caso de uso `RingOccurrence` valida se a ocorrência existe, se o alarme está habilitado e se está vencida, persiste `firing` antes do áudio e inicia o `AlarmAudioService` sem depender da UI. Chamadas repetidas são idempotentes (retomam o áudio se a ocorrência já estava `firing`, sem duplicar sessão).
- O shell Tauri registra `tauri-plugin-single-instance`; uma segunda instância com `--ring` encaminha os argumentos para a instância existente, que dispara a ocorrência e mostra a janela para permitir snooze/desligar.
- Quando o processo não está em execução, o agendador nativo inicia o binário em `--ring`; a janela é exibida porque a interação de snooze/desligar é necessária. O núcleo de disparo continua utilizável sem UI (coberto por teste de integração).
- Linux: units `systemd --user` (`klok-alarm-<id>.service/.timer`, `OnCalendar` em UTC, `Persistent=true`, `AccuracySec=1s`) quando `systemctl --user` responde; fallback em processo quando não há sessão systemd.
- Windows: tarefa em `\Klok\Klok-<id>` via `schtasks /Create /XML`, com `WakeToRun=true` e bateria permitida; autostart via `HKCU\...\Run`.
- Reconciliação idempotente em boot/login/resume/mudança de relógio/timezone/offset: persiste ocorrências antes de registrar, cancela órfãs/obsoletas, reagenda a próxima ocorrência e devolve vencidas/firing para disparo.
- O relatório de plataforma informa o backend ativo, se sobrevive ao fechamento do app e limitações de wake; nunca apresenta “alarme garantido”.

A validação física de suspensão moderna/hibernação, wake timers e políticas de energia em hardware Windows/Linux está descrita em `docs/POWER_LIFECYCLE_MATRIX.md` e deve ser executada por release.

## Consequências

- O núcleo e o modo headless precisam funcionar sem inicializar a UI.
- Permissões, bandeja e notificações são capacidades detectadas, não pressupostos.
- Se o protótipo invalidar a proposta, este ADR será substituído por outro.
