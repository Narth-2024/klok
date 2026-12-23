# ADR-012 — Modelo de processo e modo headless `--ring`

- **Status:** Proposta — validar no protótipo da Fase 5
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

## Consequências

- O núcleo e o modo headless precisam funcionar sem inicializar a UI.
- Permissões, bandeja e notificações são capacidades detectadas, não pressupostos.
- Se o protótipo invalidar a proposta, este ADR será substituído por outro.
