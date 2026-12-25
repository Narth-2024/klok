# Interface desktop (Fase 6)

A interface do Klok é uma SPA React + TypeScript + Vite executada no WebView do Tauri 2. Não há roteador nem biblioteca de estado externa: `App.tsx` mantém o estado compartilhado e a navegação entre as seis seções.

## Estrutura

| Arquivo | Responsabilidade |
|---|---|
| `src/App.tsx` | Shell, navegação, estado global, listeners de eventos, overlay de alarme ativo, banner de timer concluído e toast de erro |
| `src/lib/api.ts` | DTOs, comandos `invoke`, eventos, diálogos nativos e helpers de settings |
| `src/lib/format.ts` | Durações, datas, recorrência, disponibilidade e caminhos curtos |
| `src/lib/time.ts` | Relógio 12/24 h, data local e offset UTC |
| `src/lib/navigation.ts` | Itens de navegação e ids de página |
| `src/components/Ui.tsx` | Ícones SVG, botões, toggle, badge, modal, estados vazios/loading/erro, campos |
| `src/components/ClockFace.tsx` | Mostrador principal do relógio |
| `src/components/AlarmOverlay.tsx` | Tela de alarme ativo com soneca, desligar, volume e aviso de fallback |
| `src/pages/ClockPage.tsx` | Dashboard: relógio, próximo alarme, confiabilidade do agendador e atalhos |
| `src/pages/AlarmsPage.tsx` | Lista de alarmes, ativação, teste de som, exclusão e editor modal |
| `src/pages/TimerPage.tsx` | Criação por presets/duração, múltiplos timers, pausa/retomada/cancelamento e alerta |
| `src/pages/StopwatchPage.tsx` | Cronômetro com voltas e parciais |
| `src/pages/LibraryPage.tsx` | Importação de arquivos/pastas com progresso, busca, pré-escuta, relink, playlists e reordenação |
| `src/pages/SettingsPage.tsx` | Relógio/exibição, áudio/dispositivos, comportamento, autostart, `timer.maxActive`, backup/importação e status do scheduler |
| `src/styles.css` | Tokens de design, componentes, layout responsivo e acessibilidade |
| `e2e/app.spec.ts` + `e2e/fixtures/tauri-mock.ts` | E2E Playwright contra o bundle com mock autocontido do IPC Tauri |
| `playwright.config.ts` | Configuração Playwright (`pnpm e2e`, preview na porta 4173) |

## Fluxos principais

- **Boot:** `App` carrega settings, alarmes, mídia, playlists, áudio, dispositivos, plataforma, alarmes ativos e relógio em paralelo; o relógio local atualiza a cada 1 s (reduzindo repinturas ociosas do WebView) e o snapshot do backend é renovado a cada 30 s para acompanhar mudanças de fuso/offset.
- **Alarmes:** salvar/editar/excluir/ativar chama o comando correspondente e reconcilia no backend; a UI recarrega alarmes e mídia. O editor usa horário local + recorrência `once`/`weekly` + som da biblioteca (ou fallback embutido) + volume, fade-in e soneca. Excluir abre um `role="alertdialog"` interno ("Cancelar" / "Excluir alarme"); o backend só é chamado após a confirmação explícita.
- **Alarme ativo:** eventos `alarm://ringing` atualizam `alarms_active` e o áudio; o overlay mostra o primeiro alarme, permite soneca/desligar e volume por sessão, e exibe fila quando há mais de um. Falhas de áudio/decoder aparecem como aviso de fallback embutido.
- **Timer:** a UI calcula o restante localmente entre sincronizações e consulta `timers_list` a cada segundo enquanto há timer em execução; a conclusão é detectada no backend e anunciada por `timer://completed`, exibindo banner com "Parar alerta" (`timer_stop_alert`). Os avisos são rastreados por `timerId` e removidos quando o alerta é parado, o timer é excluído/cancelado/reiniciado/iniciado, seja pelo banner ou pelos cards da página de timers.
- **Cronômetro:** o backend mantém o cronômetro monotônico em memória; a UI interpola o tempo decorrido a cada 30 ms enquanto está em execução e renderiza voltas/parciais.
- **Biblioteca:** importação usa o diálogo nativo (`dialog:default`) e mostra progresso via `media://scan-progress`; pré-escuta é independente de alarmes; arquivos ausentes/sem permissão podem ser religados; excluir remove só a referência do banco.
- **Settings:** toggles e sliders persistem via `settings_set`; volume master também atualiza o motor de áudio; close-to-tray é aplicado no backend; autostart usa `platform_set_autostart`; "Reconciliar alarmes agora" executa `scheduler_reconcile` e mostra o relatório.
- **Backup e dados:** exportação usa diálogo nativo `save` + `backup_export`; importação usa `open` + `backup_preview`, exibe resumo e um `role="alertdialog"` de confirmação; ao confirmar, chama `backup_import`, recarrega todos os dados (`onImported`) e mostra o resultado da reconciliação. Cancelar não altera nada; erros aparecem como alerta inline. Arquivos de áudio e timers em andamento não fazem parte do backup.

## Design e acessibilidade

- Direção visual utilitária e sóbria: grafite (`#0e0f11` / `#15171a`), texto marfim (`#e8e6e1`) e um único acento carmesim (`#c82b4c`), com cores semânticas apenas para estados reais. Superfícies planas, divisórias de 1 px, raios de 4–8 px, sem gradientes, glow ou blur.
- Tipografia IBM Plex Sans (interface) e IBM Plex Mono (relógio, alarmes, timers, cronômetro e durações), empacotadas localmente em `src/assets/fonts` para uso offline.
- Layout com sidebar compacta em telas largas e faixa horizontal rolável em telas estreitas; grids colapsam em uma coluna em larguras menores. Relógio e Cronômetro ocupam a altura útil da janela sem faixa vazia inferior. O conteúdo principal rola dentro da própria área (`main`), com barra fina visível. Listas de alarmes, timers e mídia são linhas densas em um único contêiner; o status do agendador fica em Ajustes.
- Ajustes exibe os dispositivos de saída em área limitada e rolável, com contagem no título e o padrão em primeiro lugar. No Linux/ALSA, o backend descarta pseudo-dispositivos de plugin (`null`, `pipewire`, `pulse`, `jack`, `speex`, `upmix` etc.) e agrupa aliases com o mesmo nome de hardware antes de enviar a lista à UI.
- Foco visível de alto contraste (`:focus-visible`), skip link para o conteúdo, `aria-current="page"` na navegação, labels em todos os campos, `role="switch"` nos toggles e `aria-label` nos ícones.
- Modais usam `role="dialog"` (ou `role="alertdialog"` em confirmações destrutivas e no alarme ativo), `aria-modal`, foco inicial no diálogo, fechamento por `Escape` e restauração de foco. O efeito de foco/teclado roda apenas na montagem e lê `onClose` por ref, então re-renders do relógio (1 s) não roubam o foco de campos e selects.
- Estados de carregamento (`role="status"`), vazio, erro recuperável (`role="alert"` + "Tentar novamente") e toast de erro do backend.
- `prefers-reduced-motion` reduz animações e transições (validado no E2E; durações caem para 0,001 ms).
- O layout mínimo de 720 px é verificado no E2E em viewport 760×620 sem overflow horizontal.

## Verificação

```bash
pnpm lint
pnpm test          # 34 testes Vitest + Testing Library
pnpm build
pnpm e2e           # 8 cenários Playwright/Chromium
```

Os testes de `App.test.tsx` usam um backend Tauri mockado (`invoke`/`listen`/diálogo) para cobrir boot, navegação, editor de alarme, overlay/soneca/erro, settings, eventos de timer, backup e toast de erro. A suíte E2E cobre os fluxos completos no Chromium com o mesmo contrato IPC mockado. A validação visual em janela real, instalação e hardware seguem o roteiro em [MANUAL_TEST_CHECKLIST.md](MANUAL_TEST_CHECKLIST.md); detalhes em [TESTING.md](TESTING.md).
