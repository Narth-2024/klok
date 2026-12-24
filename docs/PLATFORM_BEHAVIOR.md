# Comportamento por plataforma

## Limite fundamental

Nenhum aplicativo comum garante reprodução de áudio com o computador desligado. Suspensão/hibernação dependem de hardware, firmware, configurações de energia, permissões e integração nativa. O Klok informa o nível de suporte em vez de prometer despertar universal.

## Matriz de capacidade

| Cenário | Windows | Linux | Android (futuro) |
|---|---|---|---|
| App aberto / sistema ativo | Suportar | Suportar | Suportar |
| Janela fechada, processo na bandeja/segundo plano | Suportar com configuração | Depende de sessão/DE | Não se aplica da mesma forma |
| Processo encerrado | Recuperação por tarefa/serviço conforme configuração | Recuperação por serviço/timer conforme configuração | AlarmManager nativo |
| Sistema reiniciado | Reconciliação no boot/login | Reconciliação na sessão/serviço | `BOOT_COMPLETED` + reconstrução |
| Suspenso | Condicional a wake timer/hardware/configuração | Condicional a RTC/hardware/configuração | Sistema gerencia alarmes, sujeito a políticas |
| Desligado | Não garantido | Não garantido | Não aplicável |

## Modelo de agendamento

- O Alarm Engine calcula a próxima ocorrência.
- O Scheduler Adapter registra o evento no SO ou mantém timer de processo como fallback.
- Ao iniciar, retomar ou detectar mudança de relógio/timezone, reconciliar: comparar alarmes ativos, ocorrências persistidas e tarefas registradas; remover órfãos e recriar o que falta.
- Persistir a ocorrência antes do efeito externo; idempotência por `(alarm_id, scheduled_at_utc)`.
- Registrar estado e resultado de cada tentativa; fallback explicitamente sinalizado.
- Reavaliar o relógio civil em intervalos curtos, além de reagir a eventos de resume/mudança de hora.

## Windows 11 x64

- Autostart via inicialização do usuário, com opção explícita.
- Bandeja: manter processo vivo ao fechar a janela se o usuário habilitar (preferência configurável; não ocultar silenciosamente por padrão).
- Avaliar Windows Task Scheduler para tarefas persistentes e wake-to-run; documentar permissões e configurações de energia.
- Não depender apenas de timer Rust em memória.
- Testar AC/bateria, Modern Standby, hibernação, Fast Startup e wake timers.
- Se wake timers estiverem desabilitados ou hardware não suportar, informar que o alarme só dispara com o sistema ativo.
- Empacotamento 1.0.0: NSIS por usuário (`currentUser`), idiomas `PortugueseBR`/`English`, WebView2 via `downloadBootstrapper` silencioso; instalador sem assinatura de código nesta release.

## Linux x86_64

- Autostart de sessão via XDG quando disponível; suportar KDE, GNOME e Hyprland sem acoplar a UI a um deles.
- Bandeja e notificações são capacidades detectadas. GNOME pode exigir extensão; oferecer acesso sem bandeja.
- `systemd --user` pode servir como serviço/timer de usuário quando disponível; fallback para sessão sem systemd user.
- Timers systemd persistentes recuperam execuções perdidas conforme configuração, mas não acordam automaticamente hardware suspenso.
- Wake de suspensão exige RTC/firmware e configuração específica (`WakeSystem=true` costuma exigir auxiliar privilegiado opcional); não prometer suporte universal.
- Para timers, usar `CLOCK_BOOTTIME` (inclui tempo suspenso) e persistir deadline UTC como segurança.
- Testar X11/Wayland, PipeWire/PulseAudio, fallback ALSA, diferentes DEs e políticas de energia.
- Empacotamento 1.0.0: `.deb`, AppImage e receita pacman/AUR (`pkgname: "klok-bin"`); validar o PKGBUILD em Arch/Manjaro antes de publicar no AUR. Flatpak avaliado depois por restrições de sandbox. O AppImage não embute media framework próprio e usa as bibliotecas do sistema.

## Android (fase futura)

- Bridge nativa Kotlin para `AlarmManager` e permissões de alarmes exatos.
- Solicitar permissão especial conforme versão do Android; `setAlarmClock()`, notificações de alta prioridade e tela cheia quando aplicável.
- `BOOT_COMPLETED` para reconstruir alarmes persistidos; avaliar boot antes do desbloqueio.
- `NotificationChannel` e reprodução em segundo plano/foreground service conforme permitido.
- Prever URIs do Storage Access Framework em vez de caminhos absolutos.
- Testar Doze, App Standby, restrições de fabricante, reboot e revogação de permissões.
- Informar quando permissões ou otimização de bateria comprometerem a confiabilidade.

## Áudio local (Fase 4)

- Saída via CPAL (backend do Rodio), usando o dispositivo de saída padrão do sistema; a porta `AudioOutput` lista dispositivos, mas a seleção persistente de dispositivo ainda não tem IPC/UI.
- Decodificação via Symphonia com suporte confirmado a WAV, MP3, FLAC e OGG/Vorbis; reprodução em streaming e loop para alarmes, com fade-in no início.
- **Linux:** o backend usa ALSA; requer `alsa-lib`/`pkgconf` no build e os headers `libasound2-dev` no Ubuntu/Debian. PipeWire e PulseAudio são alcançados pelos plugins ALSA do sistema; o CI Linux compila e testa decodificação/erros tipados.
- **Windows:** backend WASAPI via CPAL, sem SDK adicional; compilação validada no CI e reprodução em hardware na matriz manual.
- Falha ao abrir dispositivo retorna erro tipado e não aciona fallback; arquivo configurado ausente/ilegível/corrompido usa o WAV embutido com aviso. Remoção de dispositivo durante a reprodução invalida o stream e a próxima reprodução tenta reabrir a saída.
- Testes manuais por release devem cobrir: tocar prévia e alarme simultaneamente, parar cada um isoladamente, dois alarmes no mesmo horário, arquivo removido/corrompido, dispositivo removido durante reprodução e ausência total de saída de áudio.

## Modelo de processo (Fase 5)

Ver [ADR-012](ADR/012-modelo-processo-ring.md): instância única (`tauri-plugin-single-instance`), modo headless `klok --ring <occurrence_id>` iniciado pelo agendador nativo, com o núcleo `RingOccurrence` validando/persistindo/ reproduzindo antes da UI. A janela é exibida para permitir snooze/desligar quando o alarme dispara.

Implementação por plataforma:

- **Linux:** `SystemdUserScheduler` cria units de usuário em `$XDG_CONFIG_HOME/systemd/user` (`klok-alarm-<id>.service/.timer`) e usa `systemctl --user daemon-reload` + `enable --now`; `Persistent=true` recupera execuções perdidas. Sem `systemctl --user` funcional, o `ProcessScheduler` em processo é usado e o status é exibido na UI. Autostart escreve `~/.config/autostart/klok.desktop`; bandeja usa o tray nativo do Tauri (GNOME pode exigir extensão AppIndicator); notificações usam `notify-send` quando presente.
- **Windows:** `WindowsTaskScheduler` cria tarefas `\Klok\Klok-<id>` via `schtasks /Create /XML` com `StartBoundary` UTC, `WakeToRun=true`, `StartWhenAvailable=true` e bateria permitida; autostart via `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`; bandeja Tauri nativa.
- **Fallback em processo:** `ProcessScheduler` mantém timers em memória, com worker que compara o relógio de parede a cada 250 ms (captura ajustes de hora) e dispara ocorrências vencidas; não sobrevive ao fechamento do app.
- **Reconciliação:** executada no boot/login, após retomada/salto de relógio (>3 s), mudança de timezone/offset e após mutações de alarmes. Também há verificação de ocorrências vencidas a cada 500 ms enquanto o app está ativo. O estado do backend e avisos de wake são expostos em `platform_get_status` (Fase 6).

## Política de comunicação de confiabilidade

A interface apresenta status por plataforma:

- agendamento nativo ativo;
- fallback em processo;
- permissão ausente;
- wake não suportado;
- capacidade desconhecida.

Evitar rótulos vagos como “alarme garantido”. O usuário deve entender se o aplicativo precisa permanecer em execução e se o computador precisa estar acordado.

## Matriz de testes de plataforma

Testes manuais documentados por release:

- alarme para daqui a 1 minuto, alarme passado e alarme no limite do minuto;
- recorrência cruzando meia-noite e fim de mês/ano;
- DST (horário inexistente e ambíguo);
- ajuste manual de relógio para frente e para trás;
- mudança de timezone com alarmes ativos;
- app fechado, processo morto, logout, reboot, suspend/resume;
- dois alarmes no mesmo horário e horários próximos;
- snooze repetido e snooze próximo da próxima ocorrência;
- arquivo removido, sem permissão, corrompido e muito longo;
- dispositivo de áudio removido durante reprodução;
- banco indisponível, migration falha e banco corrompido.

A matriz detalhada de energia/ciclo de vida, com procedimento e critérios de aceite, está em [POWER_LIFECYCLE_MATRIX.md](POWER_LIFECYCLE_MATRIX.md). O checklist completo de instalação, áudio, bandeja, autostart, backup, desempenho e Windows 11 está em [MANUAL_TEST_CHECKLIST.md](MANUAL_TEST_CHECKLIST.md); o processo de empacotamento/publicação em [RELEASE.md](RELEASE.md).

## Release 1.0.0 e workflow

- Versão sincronizada em `Cargo.toml`, `apps/desktop/package.json` e `apps/desktop/src-tauri/tauri.conf.json` (`scripts/verify-release-version.mjs` valida a tag).
- `.github/workflows/release.yml` roda em tags `v*`, compila em Ubuntu 24.04 (`.deb` + AppImage) e Windows 2022 (NSIS) e anexa os artefatos a um rascunho de GitHub Release via `tauri-apps/tauri-action@v0`.
- Metadados do bundle: publisher, homepage, copyright, licença MIT + `LICENSE`, descrições, categoria `Utility` e ícones 32/64/128/128@2x/512/`.icns`/`.ico`.
- Assinatura de código não está configurada nesta release; Windows SmartScreen pode alertar sobre editor desconhecido.
- Backup/exportação e importação funcionam igualmente nas duas plataformas via UI (**Ajustes → Backup e dados**) com diálogos nativos; o arquivo JSON não inclui áudio nem dados transitórios.
