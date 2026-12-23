# ADR-006 — Plataformas e versões alvo

- **Status:** Aceita
- **Data:** 2026-12-23

## Contexto

O roadmap prioriza desktop Windows + Linux, com Android em fase futura e iOS explicitamente fora do escopo. O suporte real varia por SO, hardware, configurações de energia e permissões.

## Decisão

- **Windows:** Windows 11 x64 (build 22000+), WebView2, MSVC build tools. Empacotamento planejado: instalador NSIS.
- **Linux:** x86_64 com glibc; desenvolvimento/referência em Arch/Manjaro (rolling) e CI/empacotamento em Ubuntu 24.04+. Suportar X11 e Wayland; áudio via PipeWire/PulseAudio com fallback ALSA. Empacotamento planejado: AppImage e PKGBUILD (AUR); Flatpak avaliado depois por restrições de sandbox.
- **Android:** única plataforma móvel futura, Fase 8. API mínima e permissões a validar no início da fase.
- **iOS:** fora do escopo; não preparar arquitetura para ele.

## Consequências

- O CI precisa compilar e testar em Linux e Windows.
- A interface deve detectar capacidades (bandeja, notificações, agendador nativo, wake) em vez de presumi-las.
- A matriz de comportamento e limitações comunicadas ao usuário está em `docs/PLATFORM_BEHAVIOR.md`.
- Nenhum alarme pode prometer despertar com o computador desligado.
