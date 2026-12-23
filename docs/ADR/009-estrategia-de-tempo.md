# ADR-009 — Estratégia de tempo, timezone e DST

- **Status:** Aceita
- **Data:** 2026-12-23

## Contexto

Alarmes recorrentes não podem ser modelados como `agora + 24 horas`: mudanças de fuso, horário de verão, suspensão e ajuste manual do relógio quebram essa abordagem. Timers também não podem depender apenas de relógio de parede ou de `Instant` que para durante suspensão no Linux.

## Decisão

Usar conceitos distintos:

| Tipo | Representação |
|---|---|
| Alarme único | Data/hora local escolhida + timezone/offset resolvido + instante UTC calculado |
| Alarme recorrente | Hora local + dias da semana + timezone IANA de referência + política DST |
| Ocorrência | `occurrence_id` determinístico + instante UTC + estado + origem do agendamento |
| Timer | Duração + instante monotônico de início/pausa + deadline UTC persistido para reconciliação |
| Cronômetro | Acumulação monotônica de duração com checkpoints se persistido |

Políticas obrigatórias e testáveis:

- **Relógio civil:** o relógio de parede é relido do sistema; nunca incrementar segundos como fonte de verdade.
- **Timezones:** validar identificador IANA no domínio (`chrono-tz`).
- **Horário local inexistente (spring forward):** deslocar para frente preservando os minutos até o primeiro instante válido (ex.: 02:30 em salto de 1h vira 03:30).
- **Horário local ambíguo (fall back):** usar a primeira ocorrência (menor instante UTC, offset de DST).
- **Scheduler:** persistir a ocorrência antes do efeito externo e usar idempotência por ocorrência; recalcular após boot, login, resume, mudança de relógio/timezone e reavaliar o relógio civil em intervalos curtos.
- **Monotônico:** usar `CLOCK_BOOTTIME` no Linux (inclui tempo suspenso) e equivalente no Windows; ainda assim persistir deadline UTC porque o relógio monotônico não sobrevive a reinício.
- **Alarme perdido:** tocar se o atraso for até 10 minutos (configurável); acima disso, registrar como `missed` e notificar.
- **Toque sem fim:** duração máxima configurável, registrando como não atendido.

## Consequências

- Testes de DST, virada de meia-noite, fim de mês/ano e ajuste de relógio são obrigatórios na Fase 1.
- O cálculo de próxima ocorrência aceita relógio injetável (`FakeClock`) e não usa `sleep` em testes.
- A política DST acima precisa virar ADR próprio se for alterada.
