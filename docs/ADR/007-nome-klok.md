# ADR-007 — Nome e identidade: Klok

- **Status:** Aceita
- **Data:** 2026-12-23

## Contexto

O nome de trabalho anterior era `Clockwork`. Na Fase 0 foram propostas alternativas (Acorde, Clarim, Vigia, Compasso, Horal, Foliot e Klok) e a escolha do usuário foi `Klok`.

## Decisão

- Nome do produto e do repositório: **Klok**.
- Prefixo de crates: `klok-` (`klok-domain`, `klok-application`, `klok-infrastructure`, `klok-platform`, `klok-tauri`).
- Identifier Tauri: `com.klok.desktop` (evita conflito com a extensão `.app` do macOS).
- Direção visual inicial: monocromática escura, tipografia forte para o horário, superfícies discretas, animações respeitando `prefers-reduced-motion`.
- Ícone inicial: mostrador minimalista branco sobre fundo escuro (`apps/desktop/src-tauri/icons/`).

## Consequências

- Antes de publicação pública (crates.io, GitHub, AUR, domínios, npm, Google Play, INPI, Microsoft Store), validar disponibilidade e possíveis conflitos de marca.
- O nome provisório `Clockwork` não deve ser usado em código novo.
