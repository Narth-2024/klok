# Changelog

Todas as mudanças relevantes do Klok são registradas neste arquivo. O formato segue [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/) e o versionamento segue [Semantic Versioning](https://semver.org/lang/pt-BR/).

## [1.0.0] — 2026-12-24

Primeiro release estável para desktop (Linux x86_64 e Windows 11 x64).

### Adicionado

- **Backup e restauração:** exportação/importação em JSON versionado (`format: "klok-backup"`, `version: 1`) com alarmes, referências da biblioteca, playlists e ajustes; validação completa antes da escrita; substituição atômica em transação SQLite; limpeza de referências de som órfãs; confirmação na UI antes de substituir os dados atuais.
- **Backend de backup:** `BackupService` em `klok-application`, porta `BackupRepository` e adaptador `SqliteBackupRepository`; comandos Tauri `backup_export`, `backup_preview` e `backup_import` (limite de 32 MiB, reconciliação do scheduler após importação e parada de alarmes tocando).
- **Validação compartilhada de ajustes:** defaults e regras de `settings_set` centralizados em `klok-application::settings` e reutilizados pelo backup.
- **E2E de interface:** suíte Playwright/Chromium com mock autocontido da fronteira IPC do Tauri, cobrindo navegação, CRUD de alarmes, overlay/soneca, biblioteca/pré-escuta/importação/playlists, timer concluído, cronômetro, ajustes, backup com confirmação, erros e acessibilidade/layout estreito.
- **Testes de integração de backup:** round-trip, substituição de dados, reconciliação pós-importação, rejeição de backups inválidos sem alterar o banco, limpeza de som órfão, rollback transacional e exclusão de dados transitórios.
- **Qualidade de release:** workflow `.github/workflows/release.yml` para tags `v*` (Linux `.deb`/AppImage e Windows NSIS via `tauri-action`), metadados de pacote (publisher, licença MIT, homepage, descrições, ícones existentes), `CHANGELOG.md`, checklist manual de hardware e roteiro de release.
- **Desempenho e ciclo de vida:** script `scripts/perf-smoke.sh` para medir CPU/RSS/threads/FDs da árvore de processos do Klok em repouso, com sandbox XDG isolado e orçamentos de smoke documentados.
- **Documentação:** `docs/RELEASE.md`, `docs/MANUAL_TEST_CHECKLIST.md`, `docs/PERFORMANCE.md`, `docs/TESTING.md` e atualização de README, arquitetura, banco, UI, plataforma e roadmap.
- **Acessibilidade/eficiência:** relógio global atualizado a cada 1 s (em vez de 4 Hz) para reduzir repinturas ociosas do WebView; testes E2E verificam foco por teclado, `prefers-reduced-motion` e ausência de overflow horizontal em 760 px.

### Corrigido

- **Foco no editor de alarmes:** o modal instalava o listener de teclado/foco a cada renderização do pai; com o relógio atualizando a cada 1 s, o foco era roubado de inputs e selects enquanto o usuário digitava ou escolhia uma opção. O efeito agora roda apenas na montagem e usa a referência mais recente de `onClose`.
- **Confirmação de exclusão de alarme:** substituído o `window.confirm` nativo (que não bloqueava a exclusão no WebView) por um `alertdialog` interno com “Cancelar” e “Excluir alarme”; a exclusão só é enviada ao backend após a confirmação explícita.
- **Som de alerta do timer/fallback:** o WAV embutido passou a ser um chime estéreo de 2,6 s em 44,1 kHz (arpejo em ré maior, decaimento suave, reverb curto e loop sem cliques), gerado por `scripts/generate-fallback-sound.py`, substituindo o tom anterior de 22,05 kHz.
- **Aviso de timer concluído:** o banner global agora é sincronizado com todas as ações da página de timers — parar alerta, excluir, cancelar, reiniciar ou iniciar — e cada timer concluído é rastreado individualmente na fila de avisos. No backend, `timer_stop_alert` também encerra o estado `completed` do timer, evitando que o aviso e o botão “Parar alerta” permaneçam ativos após o silenciamento.
- **Espaço e rolagem:** Relógio e Cronômetro agora preenchem a altura disponível da janela, eliminando a grande área vazia inferior. O layout principal passou a limitar a altura da área de conteúdo e rolar internamente em Ajustes e demais páginas longas, com barra de rolagem fina visível.
- **Lista de dispositivos de saída:** a seção de Ajustes ficou limitada e rolável, mostra a contagem (`Dispositivos de saída · N`) e ordena o dispositivo padrão primeiro. No Linux, o backend remove pseudo-dispositivos de plugin do ALSA e agrupa aliases duplicados do mesmo hardware, reduzindo dezenas de entradas para os dispositivos reais.

### Alterado

- **Redesign visual:** interface desktop reestruturada na direção utilitária grafite + carmesim + IBM Plex (fontes embarcadas localmente para uso offline). Removidos gradientes, glow, blur, pílulas decorativas, textos de marketing e status técnico da sidebar; títulos diretos por seção, listas densas de alarmes/timers/mídia, atalhos compactos no relógio e status do agendador concentrado em Ajustes, preservando toda a lógica, acessibilidade e atalhos de teclado.
- Versão do workspace, app desktop e pacote Tauri promovida para `1.0.0`.
- `tauri.conf.json` com metadados de bundle, instalação NSIS por usuário (`currentUser`) em português/inglês, bootstrapper do WebView2 e configuração Linux para `.deb`/AppImage/pacman.
- `AppError::Validation` mapeado para a categoria IPC `validation`.
- CI passa a executar a suíte E2E Playwright além de lint, testes Vitest e build do frontend.

### Segurança e privacidade

- Backup lido/escrito somente no caminho escolhido pelo usuário, com limite de 32 MiB e validação estrita; nenhum byte de áudio é incluído no arquivo.
- Nenhuma conta, rede, telemetria ou envio de caminhos/metadados para serviços externos.

### Notas de release

- A validação física em hardware real (Windows 11, bandeja/autostart, áudio em dispositivo real, wake/suspensão e Doze Android) permanece documentada em `docs/MANUAL_TEST_CHECKLIST.md` e `docs/POWER_LIFECYCLE_MATRIX.md`; os pacotes são gerados sem assinatura de código nesta release.
- Android (Fase 8) não faz parte deste release; o ambiente de build Android ainda não está disponível.

## Histórico de marcos (Fases 0–6)

| Marco | Conteúdo principal |
|---|---|
| Fase 0 | Workspace Rust 2024, Tauri 2 + React/TypeScript/Vite, pnpm fixado, CI Linux/Windows, ADRs e shell mínimo |
| Fase 1 | Domínio puro: alarmes, recorrência, timezone/DST, timers, cronômetro, ocorrências idempotentes e relógio monotônico |
| Fase 2 | Persistência SQLite/SQLx com migrations embutidas, repositórios transacionais, recuperação e testes de upgrade |
| Fase 3 | Biblioteca local com `lofty`, SHA-256, scan incremental, disponibilidade/relink, busca e playlists |
| Fase 4 | Motor de áudio Rodio/CPAL/Symphonia, preview isolado, fila de alarmes, fade-in e fallback WAV embutido |
| Fase 5 | Scheduler Windows/Linux + fallback em processo, reconciliação, `--ring`, autostart, bandeja, notificações e matriz de energia |
| Fase 6 | Interface desktop completa, IPC tipado, eventos, overlay de alarme, timer/cronômetro, biblioteca e ajustes com testes Vitest |
