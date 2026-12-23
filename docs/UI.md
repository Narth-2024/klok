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
| `src/pages/SettingsPage.tsx` | Relógio/exibição, áudio/dispositivos, comportamento, autostart, `timer.maxActive` e status do scheduler |
| `src/styles.css` | Tokens de design, componentes, layout responsivo e acessibilidade |

## Fluxos principais

- **Boot:** `App` carrega settings, alarmes, mídia, playlists, áudio, dispositivos, plataforma, alarmes ativos e relógio em paralelo; o relógio local atualiza a cada 250 ms e o snapshot do backend é renovado a cada 30 s para acompanhar mudanças de fuso/offset.
- **Alarmes:** salvar/editar/excluir/ativar chama o comando correspondente e reconcilia no backend; a UI recarrega alarmes e mídia. O editor usa horário local + recorrência `once`/`weekly` + som da biblioteca (ou fallback embutido) + volume, fade-in e soneca.
- **Alarme ativo:** eventos `alarm://ringing` atualizam `alarms_active` e o áudio; o overlay mostra o primeiro alarme, permite soneca/desligar e volume por sessão, e exibe fila quando há mais de um. Falhas de áudio/decoder aparecem como aviso de fallback embutido.
- **Timer:** a UI calcula o restante localmente entre sincronizações e consulta `timers_list` a cada segundo enquanto há timer em execução; a conclusão é detectada no backend e anunciada por `timer://completed`, exibindo banner com "Parar alerta" (`timer_stop_alert`).
- **Cronômetro:** o backend mantém o cronômetro monotônico em memória; a UI interpola o tempo decorrido a cada 30 ms enquanto está em execução e renderiza voltas/parciais.
- **Biblioteca:** importação usa o diálogo nativo (`dialog:default`) e mostra progresso via `media://scan-progress`; pré-escuta é independente de alarmes; arquivos ausentes/sem permissão podem ser religados; excluir remove só a referência do banco.
- **Settings:** toggles e sliders persistem via `settings_set`; volume master também atualiza o motor de áudio; close-to-tray é aplicado no backend; autostart usa `platform_set_autostart`; "Reconciliar alarmes agora" executa `scheduler_reconcile` e mostra o relatório.

## Design e acessibilidade

- Tema monocromático escuro com tokens em `:root` (cores, raios, espaçamento, tipografia) e tipografia monoespaçada para tempos.
- Layout com sidebar fixa em telas largas e faixa horizontal rolável em telas estreitas; grids colapsam em uma coluna em larguras menores.
- Foco visível de alto contraste (`:focus-visible`), skip link para o conteúdo, `aria-current="page"` na navegação, labels em todos os campos, `role="switch"` nos toggles e `aria-label` nos ícones.
- Modais usam `role="dialog"`, `aria-modal`, foco inicial no diálogo, fechamento por `Escape` e restauração de foco; overlay de alarme usa `role="alertdialog"`.
- Estados de carregamento (`role="status"`), vazio, erro recuperável (`role="alert"` + "Tentar novamente") e toast de erro do backend.
- `prefers-reduced-motion` reduz animações e transições.

## Verificação

```bash
pnpm --dir apps/desktop lint
pnpm --dir apps/desktop test
pnpm --dir apps/desktop build
```

Os testes de `App.test.tsx` usam um backend Tauri mockado (`invoke`/`listen`/diálogo) para cobrir boot, navegação, editor de alarme, overlay/soneca/erro, settings, eventos de timer e toast de erro. A validação visual em janela real e o roteiro manual ficam na Fase 7.
