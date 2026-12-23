# ADR-011 — pnpm fixado e estratégia de toolchain

- **Status:** Aceita
- **Data:** 2026-12-23

## Contexto

O roadmap pede escolher npm/pnpm e fixar o package manager, além de fixar toolchain Rust e dependências em lockfiles para builds reproduzíveis.

## Decisão

- **Frontend:** pnpm fixado em `packageManager: "pnpm@12.20.0"` no `package.json` raiz, com workspace em `pnpm-workspace.yaml` (`apps/*`). `pnpm-lock.yaml` é commitado. Node >= 24; CI usa Node 26.
- **Rust:** workspace com `rust-toolchain.toml` (`channel = "stable"`, componentes `rustfmt` e `clippy`), `edition = "2024"`, `rust-version = "1.92"` (mínimo exigido pelo Tauri 2.13), lints de workspace e `Cargo.lock` commitado.
- **Dependências JS nativas/Tauri:** `@tauri-apps/api` e `@tauri-apps/cli` fixados pelo lockfile; comandos Tauri via scripts `pnpm tauri ...`.
- **CI:** `pnpm install --frozen-lockfile`, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --workspace` em Linux e Windows.

## Consequências

- O ambiente local atual usa Rust do sistema (1.100.0) e pnpm 12.20.0; em outras máquinas o `rust-toolchain.toml` + rustup alinham a toolchain.
- O TypeScript está fixado em `~6.0.3` por incompatibilidade do `typescript-eslint` 8.x com TypeScript 7.
- Atualizações de dependências devem ser feitas de forma deliberada, com lockfiles atualizados e CI verde.
