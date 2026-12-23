# ADR-002 — Tauri 2 como shell desktop

- **Status:** Aceita
- **Data:** 2026-12-23

## Contexto

É necessário um aplicativo desktop offline-first para Windows 11 e Linux, com interface customizada, acesso a arquivos locais, áudio, bandeja e agendamento nativo, mantendo a possibilidade futura de Android.

## Decisão

Usar Tauri 2 como shell desktop. O binário Rust compõe os crates de domínio/aplicação/infraestrutura e expõe comandos e eventos tipados à interface React. Permissões Tauri ficam restritas ao mínimo necessário em `capabilities/`. O contrato IPC atual é o comando `clock_get_current`; novos comandos seguem a convenção `dominio_acao`.

## Consequências

- Instaladores menores e uso do WebView do sistema em comparação com bundling de browser completo.
- Diferenças de WebView entre Windows e Linux precisam ser testadas nos dois sistemas.
- Dependências, plugins e capabilities devem ser revisados a cada release por segurança.
- O caminho para Android na Fase 8 reaproveita o núcleo Rust e exige bridge nativa Kotlin.
