# Release desktop 1.0.0

Este documento descreve como gerar, verificar e publicar o Klok desktop. O release 1.0.0 tem como alvos **Linux x86_64** (`.deb`, AppImage e receita pacman) e **Windows 11 x64** (instalador NSIS). macOS, iOS e Android não fazem parte deste release.

## Pré-requisitos

- Versão sincronizada em `Cargo.toml` (workspace), `apps/desktop/package.json` e `apps/desktop/src-tauri/tauri.conf.json`. O workflow de release falha se a tag `vX.Y.Z` não corresponder a `apps/desktop/package.json`.
- Linux (Ubuntu 24.04+): `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `librsvg2-dev`, `libayatana-appindicator3-dev`, `libasound2-dev`, `pkg-config`, `patchelf`, `build-essential`, `curl`, `wget`, `file`, `libxdo-dev`, `libssl-dev`.
- Windows 11 x64: WebView2, Visual Studio Build Tools (MSVC), Rust estável e Node 26/pnpm 12.20.0.
- Ícones em `apps/desktop/src-tauri/icons/` (32, 64, 128, 128@2x, 512, `.icns`, `.ico` e variantes Windows/Android).
- `CHANGELOG.md` atualizado e `docs/MANUAL_TEST_CHECKLIST.md` revisado.

## Verificação local antes de marcar a tag

```bash
# Rust
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace

# Frontend
pnpm install --frozen-lockfile
pnpm lint
pnpm test
pnpm build
pnpm e2e

# Shell desktop (sem empacotar)
pnpm tauri build --no-bundle

# Empacotamento Linux (requer dependências de bundle)
pnpm tauri build --bundles deb,appimage
```

Em Linux, o empacotamento pode ser validado sem publicar nada. O workflow de CI executa fmt/clippy/testes Rust em Ubuntu e Windows, lint/test/build do frontend e a suíte E2E Playwright.

## Empacotamento

### Linux

- **`.deb`:** `Klok_1.0.0_amd64.deb` (pacote `klok`, seção `utils`, prioridade `optional`, dependências `libasound2`, `libwebkit2gtk-4.1-0` e `libgtk-3-0`, licença MIT, ícone e `.desktop` gerados pelo Tauri).
- **AppImage:** `Klok_1.0.0_amd64.AppImage` (sem bundle de media framework próprio; usa o sistema).
- **pacman/AUR:** `tauri.conf.json` define `pkgname: "klok-bin"`. O comando `makepkg` não roda no Ubuntu do CI; a receita PKGBUILD deve ser gerada/validada em Arch/Manjaro antes de publicar no AUR (o bundle pacman do Tauri pode ser usado como base).

### Windows

- **NSIS:** instalador por usuário (`currentUser`, sem exigir administrador), idiomas `PortugueseBR` e `English`, sem seletor de idioma; WebView2 via `downloadBootstrapper` silencioso quando ausente.
- O instalador inclui atalhos e desinstalador gerados pelo Tauri; os dados ficam em `%APPDATA%\com.klok.desktop` (ou diretório retornado por `default_data_dir`).

### Metadados do bundle

`apps/desktop/src-tauri/tauri.conf.json` define `productName: "Klok"`, identificador `com.klok.desktop`, versão `1.0.0`, publisher, homepage, copyright, licença MIT com `LICENSE`, descrições curta/longa e categoria `Utility`.

## Workflow de release

`.github/workflows/release.yml` dispara em tags `v*`:

1. Verifica se `apps/desktop/package.json` tem a mesma versão da tag.
2. Compila em matriz `ubuntu-24.04` (deb/AppImage) e `windows-2022` (NSIS).
3. `tauri-apps/tauri-action@v0` cria/atualiza um **rascunho de GitHub Release** com os artefatos anexados.

Publicação:

```bash
git tag v1.0.0
git push origin v1.0.0
```

Depois que o workflow terminar, revisar o rascunho da release, anexar/confirmar checksums e notas (copiar o bloco 1.0.0 do `CHANGELOG.md`), validar os artefatos em máquinas limpas conforme o checklist manual e então publicar.

## Assinatura e confiança

- Esta release não é assinada com certificado de código. No Windows, o SmartScreen pode exibir aviso de editor desconhecido; no Linux, o AppImage pode exigir `chmod +x`.
- Antes de uma release futura, configurar assinatura Authenticode/NSIS no Windows e, se aplicável, assinatura/notarização dos artefatos Linux. Não embutir segredos no repositório.

## Checklist de publicação

- [ ] Versão sincronizada (`Cargo.toml`, `package.json`, `tauri.conf.json`) e `Cargo.lock` atualizado.
- [ ] `CHANGELOG.md` com a data e o conteúdo da release.
- [ ] `cargo fmt --check`, clippy, testes Rust, lint/test/build frontend e E2E verdes.
- [ ] `pnpm tauri build --no-bundle` e, em Linux, `pnpm tauri build --bundles deb,appimage` concluídos.
- [ ] Instalação, upgrade e desinstalação testados em Linux e Windows limpos (ver `MANUAL_TEST_CHECKLIST.md`).
- [ ] Matriz manual de hardware/energia/áudio registrada com data, SO, DE e resultado.
- [ ] Rascunho da release revisado, artefatos anexados e notas publicadas.
- [ ] Tag `v1.0.0` e branch de release preservadas no repositório.

## Rollback

- Se um artefato for publicado com defeito, marcar a release como pré-release/rascunho ou remover a tag remota e republicar uma versão de patch (`1.0.1`), nunca reescrevendo a tag já distribuída.
- O banco local é versionado por migrations; restaurar um backup exportado antes de downgrades que envolvam mudanças destrutivas de schema.
- Orientações de suporte ao usuário: exportar backup em **Ajustes → Backup e dados** antes de atualizar ou trocar de máquina.
