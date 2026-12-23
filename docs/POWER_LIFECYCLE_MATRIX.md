# Matriz de energia e ciclo de vida

Esta matriz cobre o comportamento do scheduler do Klok em eventos de energia e ciclo de vida. Limites fundamentais: nenhum app comum garante disparo com o computador desligado; wake de suspensão depende de hardware/firmware/política de energia.

## Legenda

- **Auto:** coberto por teste automatizado no repositório.
- **Manual:** requer hardware/sessão real; registrar data, distro/Windows, DE, versão e resultado.
- **N/A:** não se aplica.

## Cenários

| Cenário | Linux | Windows | Evidência |
|---|---|---|---|
| Alarme futuro com app aberto | Auto + Manual | Auto + Manual | `phase5_scheduler.rs` (reconciliação/ticker), teste manual de 1 min |
| Alarme vencido enquanto app dorme (salto de relógio) | Auto + Manual | Auto + Manual | `suspend_jump_returns_due_occurrence_and_schedules_next`; salto de >3 s no ticker |
| Snooze e novo disparo | Auto + Manual | Auto + Manual | `snooze_uses_snoozed_until_as_trigger_and_survives_reconcile` |
| App fechado (processo encerrado) | Manual | Manual | `systemd --user` ou Task Scheduler chama `--ring` |
| Reboot/login | Manual | Manual | `Persistent=true` / `StartWhenAvailable`; reconciliação inicial |
| Logout/login na mesma sessão | Manual | Manual | Units de usuário/tarefas permanecem; reconciliação no próximo login |
| Suspender e retomar sem acordar | Manual | Manual | App retoma e reconcilia ocorrências vencidas; não prometer wake |
| Suspender com wake timer | Manual | Manual | Linux: RTC/`WakeSystem` exige configuração privilegiada; Windows: `WakeToRun` depende de política de energia |
| Hibernação / Fast Startup | Manual | Manual | Validar se ocorrência vencida dispara ao retomar; não garantir com sistema desligado |
| Mudança manual de relógio para frente | Auto + Manual | Auto + Manual | Detecção de salto no ticker + reconciliação |
| Mudança manual de relógio para trás | Auto + Manual | Auto + Manual | Ocorrência futura compatível é mantida; órfãs removidas |
| Mudança de timezone/DST | Auto + Manual | Auto + Manual | Detecção de timezone/offset no ticker; cálculo DST no domínio |
| Alarme editado/desabilitado | Auto | Auto | `disabling_and_editing_alarms_cancels_stale_occurrences` |
| Ocorrência órfã no scheduler | Auto | Auto | `reconcile_removes_orphans_and_recovers_after_boot` |
| Processo reiniciado com ocorrência `firing` | Auto + Manual | Auto + Manual | Reconciliação retorna `firing`; `RingOccurrence::AlreadyFiring` rearma áudio sem duplicar |
| Fallback em processo sem systemd | Auto + Manual | N/A | `ProcessScheduler` + `process_scheduler_worker_fires_due_occurrence` |
| Wake timers desabilitados por política | Manual | Manual | UI deve exibir limitação; alarme dispara na próxima retomada/atividade |

## Procedimento manual mínimo por release

1. Criar alarme único para +2 min com app aberto; verificar tela ativa, áudio, snooze (9 min) e dismiss.
2. Repetir com janela fechada (bandeja) e depois com processo encerrado; validar a fonte do disparo (`systemctl --user list-timers` / `schtasks /Query /TN \Klok\...`).
3. Suspender por 5 min com alarme para +2 min; registrar se o aparelho acordou e se o alarme disparou ao retomar.
4. Reiniciar a máquina e verificar reconciliação (`scheduler://reconciled`, `platform_get_status`).
5. Alterar relógio +1 h e -1 h com alarme ativo; verificar cancelamento/reagendamento sem duplicidade.
6. Alterar timezone e verificar que alarmes recorrentes permanecem no horário civil configurado.
7. Matar o processo durante o disparo e reabrir; verificar que a ocorrência `firing` retoma o áudio uma única vez.
8. Registrar consumo de CPU/memória em repouso (app aberto, sem áudio) por 5 min: meta indicativa < 2% CPU em um núcleo e RAM estável (sem crescimento contínuo).
