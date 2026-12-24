# Checklist manual de hardware e release

Este roteiro cobre o que os testes automatizados não conseguem validar: instalação real, WebView/áudio físico, bandeja, autostart, wake/suspensão e integração com o sistema operacional. Registrar em cada release: **data, versão, SO/build, arquitetura, DE/compositor, saída de áudio, modelo da máquina e resultado**.

Status no repositório: roteiro pronto; a execução física abaixo é uma etapa de release (hardware Windows 11 e sessão Linux real). O CI cobre compilação/testes, e a suíte Playwright cobre a UI com o backend IPC mockado.

## 1. Instalação e ciclo de pacote

### Linux x86_64 (Ubuntu 24.04+ e Arch/Manjaro)

- [ ] Instalar o `.deb` em máquina limpa (`sudo apt install ./Klok_1.0.0_amd64.deb`); abrir pelo menu de aplicativos e conferir ícone/nome.
- [ ] Executar o AppImage após `chmod +x`; confirmar que inicia sem instalação e que o ícone aparece corretamente.
- [ ] (Arch/Manjaro) Validar a receita `klok-bin`/PKGBUILD gerada e instalar via pacman.
- [ ] Atualizar de uma instalação anterior preservando banco, alarmes e ajustes.
- [ ] Desinstalar: conferir que o binário/atalhos somem e que os dados em `~/.local/share/com.klok.desktop` permanecem até decisão do usuário.
- [ ] Verificar que o app inicia sem internet e sem conta.

### Windows 11 x64

- [ ] Executar o instalador NSIS como usuário comum (`currentUser`), em português e inglês; confirmar que não exige administrador.
- [ ] Confirmar instalação do WebView2 quando ausente (bootstrapper silencioso) e funcionamento offline depois de instalado.
- [ ] Abrir pelo menu Iniciar, conferir ícone, versão em **Ajustes → Plataforma** (`1.0.0`) e desinstalação pelo Painel de Controle/Configurações.
- [ ] Atualizar sobre versão anterior preservando `%APPDATA%\com.klok.desktop`.
- [ ] Confirmar ausência de erro do Windows Defender/SmartScreen além do aviso esperado de editor desconhecido (build sem assinatura).

## 2. Shell, acessibilidade e responsividade

- [ ] Navegar pelas seis seções por mouse e teclado; `aria-current` acompanha a seção ativa.
- [ ] Tab inicia em “Pular para o conteúdo”; foco visível em botões, switches, sliders e campos.
- [ ] Modais (alarme, confirmação de importação) recebem foco, fecham com `Escape`/clique no fundo e restauram o foco.
- [ ] Redimensionar para a largura mínima (720 px) sem overflow horizontal; testar também janela maximizada e tela HiDPI.
- [ ] Ativar `prefers-reduced-motion` no SO e confirmar ausência de animações longas.
- [ ] Leitor de tela (Orca/NVDA): títulos, labels, switches, alertas e diálogos são anunciados de forma compreensível.

## 3. Relógio, alarmes, timer e cronômetro

- [ ] Relógio acompanha mudança de horário do sistema e formato 12/24 h, segundos e data pelas configurações.
- [ ] Criar alarme único para +2 min, alarme semanal, editar, desativar, reativar e excluir; conferir persistência após reiniciar o app.
- [ ] Alarme dispara com janela aberta: overlay, som, volume, soneca e desligar; sem disparo duplicado.
- [ ] Alarme dispara com janela fechada na bandeja (`Fechar para a bandeja` ligado) e com processo encerrado via scheduler nativo.
- [ ] Soneca dispara novamente no horário configurado; alterar relógio para frente/trás e timezone sem duplicar ocorrências.
- [ ] Criar múltiplos timers até `timer.maxActive`, pausar/retomar/cancelar/reiniciar; conclusão toca alerta e “Parar alerta” silencia.
- [ ] Cronômetro: iniciar, voltas, pausar, retomar, resetar; tempo permanece correto ao trocar de tela.

## 4. Áudio e biblioteca local

- [ ] Importar arquivos WAV, MP3, FLAC e OGG/Vorbis e uma pasta com subpastas; conferir metadados, duração, progresso e busca.
- [ ] Arquivo ausente/sem permissão aparece como indisponível; relink funciona sem apagar o original.
- [ ] Pré-escuta isolada: tocar preview durante alarme não silencia o alarme; parar cada um isoladamente.
- [ ] Alarme com som da biblioteca, volume/fade-in e fallback embutido quando o arquivo é removido/corrompido.
- [ ] Dois alarmes no mesmo horário: fila FIFO, um audível por vez, promoção ao desligar/sonecar.
- [ ] Dispositivo de saída ausente ou removido durante a reprodução: erro tipado/aviso e recuperação na próxima reprodução.
- [ ] Testar saídas PipeWire/PulseAudio/ALSA no Linux e WASAPI no Windows; fones/HDMI/bluetooth quando disponíveis.
- [ ] Playlists: criar, renomear, adicionar, remover, reordenar, excluir; originais no disco intactos.

## 5. Backup, importação e dados

- [ ] Exportar backup com alarmes, mídia, playlists e ajustes; conferir que o JSON não contém áudio e que o resumo bate com a UI.
- [ ] Importar backup válido: confirmação mostra resumo, dados atuais são substituídos, scheduler reconcilia e UI recarrega.
- [ ] Cancelar importação não altera dados.
- [ ] Importar arquivo inválido/versão futura/JSON quebrado: erro exibido e dados atuais intactos.
- [ ] Importar backup com referência de som inexistente: alarme mantido com som de emergência.
- [ ] Fechar e reabrir o app após importação: dados persistem.
- [ ] Confirmar que timers em andamento, cronômetro e ocorrências não entram no backup.

## 6. Plataforma, bandeja, autostart e energia

Seguir também `POWER_LIFECYCLE_MATRIX.md`.

### Linux

- [ ] Com `systemd --user` ativo, conferir units `klok-alarm-*.timer/.service` e `systemctl --user list-timers`; status “Agendador nativo (systemd --user)”.
- [ ] Sem `systemd --user` funcional, confirmar fallback em processo explícito na UI e disparo com app aberto.
- [ ] Ativar/desativar “Iniciar com o sistema” e conferir `~/.config/autostart/klok.desktop`; testar logout/login.
- [ ] Bandeja (KDE/GNOME com extensão/Hyprland conforme suporte): abrir, ocultar, “Sair”.
- [ ] Notificação local ao disparar com `notify-send` disponível; desativar notificações nas configurações.
- [ ] Suspender por 5 min com alarme para +2 min: registrar se acordou; ao retomar, confirmar disparo/reconciliação sem duplicidade.
- [ ] Reiniciar a máquina com alarme futuro e conferir reconciliação no login (`scheduler://reconciled`/lista de alarmes).
- [ ] Matar o processo durante disparo e reabrir: ocorrência `firing` retoma o áudio uma única vez.
- [ ] Ajustar relógio +1 h/−1 h e timezone; conferir reagendamento.

### Windows

- [ ] Conferir tarefas `\Klok\Klok-<id>` em `schtasks /Query /TN` com `WakeToRun`, `StartWhenAvailable` e horário UTC.
- [ ] Testar autostart em `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
- [ ] Testar bandeja (abrir, ocultar, sair), notificação e `Fechar para a bandeja`.
- [ ] Testar AC/bateria, Modern Standby, suspensão e hibernação; registrar se o wake timer acordou a máquina e se o alarme disparou ao retomar.
- [ ] Testar Fast Startup/reboot e mudança manual de relógio/timezone.
- [ ] Confirmar que o modo `klok-tauri --ring <occurrence_id>` (ou binário renomeado `klok` no pacote) é aceito pelo scheduler e abre a janela para soneca/desligar.

## 7. Desempenho e ciclo de vida

- [ ] Em sessão real ociosa, executar `scripts/perf-smoke.sh` por 5 min (`KLOK_PERF_SECONDS=300`) e arquivar CSV/resumo; comparar com `docs/PERFORMANCE.md`.
- [ ] Medir com alarme ativo e com timer em execução; registrar CPU, RSS e ausência de crescimento contínuo.
- [ ] Abrir/fechar janela, trocar de seção, tocar preview e repetir por 15 min; RSS deve estabilizar (sem vazamento aparente).
- [ ] Confirmar que o app não impede suspensão nem consome CPU anormal após retomada.

## 8. Segurança, privacidade e recuperação

- [ ] Monitorar rede (ex.: `ss`/Resource Monitor) durante uso normal: nenhuma conexão de rede do app.
- [ ] Verificar permissões de arquivos do banco/backup e que logs não expõem conteúdo de áudio.
- [ ] Corromper uma cópia do banco em ambiente de teste: app reporta erro tipado sem panic e preserva o arquivo para diagnóstico/restauração de backup.
- [ ] Confirmar que remover mídia da biblioteca não apaga o arquivo original.

## 9. Fora do escopo desta release

- Android (Fase 8): bloqueado neste ambiente pela ausência de Android SDK/NDK, `adb`/`sdkmanager` e targets Rust Android. O roteiro Android (AlarmManager, permissões exatas, boot receiver, Doze, reboot, fabricantes) fica para a fase mobile.
- iOS/macOS: explicitamente fora do escopo.
