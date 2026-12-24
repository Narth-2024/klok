# Klok

Aplicativo desktop **local-first** de relógio, alarmes, temporizadores, cronômetro e biblioteca de áudio local.

> **Status:** Fases 0 a 7 implementadas — release desktop **1.0.0** para Linux x86_64 e Windows 11 x64, com backup/restauração versionada, E2E Playwright, empacotamento e workflow de release. A compilação Windows é validada no CI; a validação física de instaladores, áudio, bandeja/autostart e wake/suspensão em hardware real segue o roteiro em [docs/MANUAL_TEST_CHECKLIST.md](docs/MANUAL_TEST_CHECKLIST.md). A Fase 8 (Android) está bloqueada neste ambiente pela ausência de Android SDK/NDK, `adb`/`sdkmanager` e targets Rust Android.

## Decisões principais

| Área | Decisão |
|---|---|
| Núcleo | Rust, arquitetura hexagonal (ports and adapters) |
| Desktop | Tauri 2 |
| Interface | React + TypeScript + Vite |
| Gerenciador de pacotes | pnpm 12.20.0 |
| Persistência | SQLite + SQLx (Fases 2–3) |
| Biblioteca de mídia | Scanner local com `lofty`, fingerprints SHA-256 e playlists (Fase 3) |
| Áudio | Arquivos locais: Rodio 0.23 + CPAL + Symphonia, WAV/MP3/FLAC/OGG/Vorbis (Fase 4) |
| Plataformas iniciais | Windows 11 x64 + Linux x86_64 (Arch/Manjaro e Ubuntu 24.04+) |
| Mobile futuro | Android (Fase 8); iOS fora do escopo |
| Dados | Sem conta, sem nuvem, sem telemetria obrigatória |

O nome `Klok` é o nome de trabalho confirmado na Fase 0. Antes de publicação pública, validar disponibilidade em crates.io, GitHub, AUR, domínios e registros de marca.

## Estrutura do repositório

```text
klok/
├── apps/
│   ├── desktop/
│   │   ├── src/                  # React + TypeScript
│   │   ├── src-tauri/            # Shell Tauri (klok-tauri)
│   │   │   ├── src/
│   │   │   ├── capabilities/
│   │   │   ├── icons/
│   │   │   └── tauri.conf.json
│   │   └── package.json
│   │       ├── e2e/              # Playwright (UI contra mock IPC do Tauri)
│   │       └── playwright.config.ts
│   └── android/                  # README da fase futura (bloqueada sem SDK)
├── crates/
│   ├── domain/                   # klok-domain: tipos e regras puras
│   ├── application/              # klok-application: casos de uso e portas
│   ├── infrastructure/           # klok-infrastructure: adaptadores concretos
│   └── platform/                 # klok-platform: capacidades nativas por SO
├── scripts/
│   ├── perf-smoke.sh             # CPU/RSS/threads/FDs do app release
│   └── verify-release-version.mjs
├── docs/
│   ├── PRODUCT_SPEC.md
│   ├── ARCHITECTURE.md
│   ├── DATABASE.md
│   ├── PLATFORM_BEHAVIOR.md
│   ├── RELEASE.md
│   ├── MANUAL_TEST_CHECKLIST.md
│   ├── PERFORMANCE.md
│   ├── TESTING.md
│   ├── ROADMAP.md
│   └── ADR/
├── migrations/                   # Migrations SQLite versionadas
├── tests/                        # Integração e fixtures
├── .github/workflows/ci.yml      # fmt/clippy/test + frontend + E2E
├── .github/workflows/release.yml # tag v* → .deb/AppImage + NSIS
├── CHANGELOG.md
├── Cargo.toml
├── rust-toolchain.toml
└── README.md
```

## Requisitos

- **Rust** estável (testado com 1.100.0; mínimo do workspace: 1.92, exigido pelo Tauri 2.13). `rustfmt` e `clippy` são obrigatórios.
- **Node.js** >= 24 (testado com 26.13.1).
- **pnpm** 12.20.0 (fixado em `package.json`).
- **Linux:** GTK 3, WebKitGTK 4.1, libsoup 3, `librsvg2`, `patchelf` para empacotar e ALSA dev para compilar o backend de áudio (CPAL/ALSA). No Arch/Manjaro: `webkit2gtk-4.1`, `gtk3`, `libsoup3`, `librsvg`, `alsa-lib`, `pkgconf`. No Ubuntu/Debian: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `librsvg2-dev`, `patchelf`, `libasound2-dev`, `pkg-config`.
- **Windows:** Windows 11 x64 com WebView2 e Visual Studio Build Tools (MSVC). O backend de áudio usa WASAPI via CPAL e não exige SDK adicional.
- **E2E:** Chromium do Playwright (`pnpm --dir apps/desktop exec playwright install chromium`); o script `pnpm e2e` sobe o bundle de produção automaticamente.

O ambiente atual usa o Rust do sistema (Arch/Manjaro). Em outra máquina, `rustup` com `rust-toolchain.toml` instala a toolchain e os componentes fixados. O pnpm está fixado via `packageManager`; o pnpm 12 pode ser ativado com `corepack enable`.

## Como rodar

```bash
# Instalar dependências do frontend
pnpm install

# Interface web isolada (sem shell Tauri)
pnpm dev

# Aplicativo desktop em desenvolvimento
pnpm tauri dev

# Build do aplicativo desktop
pnpm tauri build
```

Pacotes de distribuição 1.0.0: NSIS (Windows 11), `.deb` e AppImage (Linux x86_64); a receita pacman/AUR usa `pkgname: "klok-bin"`. O workflow `.github/workflows/release.yml` cria um rascunho de release em tags `v*`. Passo a passo, assinatura e checklist em [docs/RELEASE.md](docs/RELEASE.md).

## Qualidade

```bash
# Rust
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace

# Frontend
pnpm lint
pnpm test
pnpm build
pnpm e2e

# Desempenho (após build release)
pnpm tauri build --no-bundle
KLOK_PERF_SECONDS=45 scripts/perf-smoke.sh
```

O CI em `.github/workflows/ci.yml` executa lint, testes Vitest, build e E2E Playwright no frontend e, em matriz Ubuntu + Windows, `fmt`, `clippy -D warnings` e `cargo test --workspace`. No Linux o job instala `libasound2-dev` e `pkg-config` além das dependências do Tauri. Detalhes das camadas de teste em [docs/TESTING.md](docs/TESTING.md) e da linha de base de desempenho em [docs/PERFORMANCE.md](docs/PERFORMANCE.md).

O motor de áudio expõe reprodução em streaming, preview isolado, fila de alarmes simultâneos e fallback embutido, conectado ao shell Tauri e à biblioteca/pré-escuta na interface (Fases 4–6). O frontend usa IPC tipado (`apps/desktop/src/lib/api.ts`) e testes Vitest/Testing Library; veja [ADR-005](docs/ADR/005-audio-local.md), [ADR-015](docs/ADR/015-politica-audio-alarmes.md) e [UI](docs/UI.md).

## Fluxo Git

- A branch principal é `main`.
- O repositório local está configurado com `core.hooksPath=.githooks` (reexecute `git config core.hooksPath .githooks` após clonar).
- `.githooks/pre-push` bloqueia push direto para `main`; use branches curtas e abra PR. Em caso de necessidade explícita, `KLOK_ALLOW_MAIN_PUSH=1` libera o hook.
- Commits pequenos, com escopo claro. Decisões arquiteturais mudam com ADR numerado em `docs/ADR/`.

## Documentação

- [Arquitetura](docs/ARCHITECTURE.md)
- [Especificação do produto](docs/PRODUCT_SPEC.md)
- [Banco de dados](docs/DATABASE.md)
- [Comportamento por plataforma](docs/PLATFORM_BEHAVIOR.md)
- [Interface desktop](docs/UI.md)
- [Estratégia de testes](docs/TESTING.md)
- [Desempenho e linha de base](docs/PERFORMANCE.md)
- [Release e empacotamento](docs/RELEASE.md)
- [Checklist manual de hardware](docs/MANUAL_TEST_CHECKLIST.md)
- [Changelog](CHANGELOG.md)
- [Roadmap e status das fases](docs/ROADMAP.md)
- [Registro de decisões (ADRs)](docs/ADR/README.md)

## Licença

MIT — veja [LICENSE](LICENSE).
