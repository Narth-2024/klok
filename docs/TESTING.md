# Estratégia de testes

O Klok combina testes unitários Rust, integração de casos de uso/persistência, testes de componentes React, E2E de navegador e uma matriz manual de hardware. Cada camada cobre um risco diferente; nenhuma substitui as outras.

## Comandos

```bash
# Rust
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace

# Frontend
pnpm lint
pnpm test          # Vitest + Testing Library (jsdom)
pnpm build
pnpm e2e           # Playwright/Chromium contra o bundle de produção
```

`pnpm e2e` executa `pnpm build && pnpm preview` automaticamente (porta 4173) e usa o Chromium instalado pelo Playwright (`pnpm --dir apps/desktop exec playwright install chromium` se necessário). No CI o navegador é instalado antes da suíte.

## Camadas

| Camada | Local | Cobertura principal |
|---|---|---|
| Domínio | `crates/domain` | Alarmes, recorrência/DST, transições, timers, cronômetro, fila de áudio, IDs |
| Aplicação | `crates/application`, `tests/integration` | Casos de uso, scheduler, áudio, mídia, playlists, settings, backup |
| Persistência | `tests/integration/tests/phase2_persistence.rs`, `phase3_media_library.rs`, `phase7_backup.rs` | Migrations/upgrade, transações, FK/cascata, rollback, corrupção |
| Plataforma | `crates/platform`, `tests/integration/tests/phase5_scheduler.rs` | `--ring`, units systemd, XML Task Scheduler, autostart, fallback em processo |
| Frontend | `apps/desktop/src/**/*.test.ts(x)` | API tipada, formatação/tempo, relógio, shell, editor, overlay, eventos, backup |
| E2E | `apps/desktop/e2e/app.spec.ts` | Fluxos completos da SPA no Chromium |
| Manual | `docs/MANUAL_TEST_CHECKLIST.md`, `docs/POWER_LIFECYCLE_MATRIX.md` | Instaladores, áudio/dispositivo físico, bandeja, autostart, wake/suspensão, Windows 11 |

## E2E Playwright

A suíte sobe o bundle de produção e injeta, antes do carregamento da página, um mock autocontido de `window.__TAURI_INTERNALS__` (`e2e/fixtures/tauri-mock.ts`). O mock implementa os comandos IPC usados pela UI, o registro de eventos (`plugin:event|listen/unlisten`), diálogos nativos (`plugin:dialog|open/save`) e um backend em memória com alarmes, mídia, playlists, timers, cronômetro, settings, plataforma e backup. Isso exercita o código real de React, roteamento por estado, listeners, diálogos e chamadas `invoke`, sem depender de uma janela WebKitGTK/WebView2.

Cenários cobertos em `e2e/app.spec.ts`:

1. Boot do dashboard, versão `1.0.0`, status do scheduler e navegação pelas seis seções.
2. Criar alarme pelo modal, validar payload `alarm_save`, desativar e excluir com confirmação nativa.
3. Overlay de alarme via evento `alarm://ringing`, ajuste de volume e soneca.
4. Biblioteca: busca, pré-escuta/parada, importação com diálogo e progresso, criação de playlist e inclusão de faixa.
5. Timer: preset, criação/início, evento `timer://completed`, banner e “Parar alerta”.
6. Cronômetro: iniciar, volta, pausar e resetar.
7. Ajustes: persistência de toggle, autostart, exportação de backup, importação com `alertdialog` de confirmação e recarga dos dados, além de erro inline em falha de `settings_set`.
8. Acessibilidade/layout: skip link por Tab, `prefers-reduced-motion`, viewport 760×620 sem overflow horizontal em todas as seções.

Limite conhecido: o mock valida o contrato de frontend, não o comportamento nativo do Tauri/WebKit. A validação do shell real (janela, bandeja, diálogos nativos, áudio, scheduler) está no checklist manual e nos testes de integração Rust; `tauri-driver`/WebKitWebDriver não está disponível neste ambiente Linux de desenvolvimento.

## Backup (Fase 7)

`tests/integration/tests/phase7_backup.rs` cobre:

- exportação → importação em outro banco com substituição (não merge), preservação de campos, playlists, settings e reconciliação pós-importação;
- formato/versão e preview, exclusão de áudio, timers, ocorrências e cronômetro;
- rejeição de JSON inválido, formato/versão errados, IDs duplicados, volume/fade/snooze fora dos limites, timezone/horário/recorrência inválidos, caminho canônico duplicado, playlist com mídia inexistente/duplicada, settings desconhecidos ou inválidos — sempre sem alterar o banco atual;
- limpeza de `soundId` órfão para fallback embutido;
- rollback da transação em falha de FK no meio da substituição.

## CI

`.github/workflows/ci.yml` executa:

- **frontend:** lint, Vitest, build e Playwright/Chromium em Ubuntu;
- **rust:** fmt, clippy `-D warnings` e `cargo test --workspace` em Ubuntu e Windows.

O workflow de release (`.github/workflows/release.yml`) é separado e só roda em tags `v*`.
