# ADR-003 — React + TypeScript + Vite na interface

- **Status:** Aceita
- **Data:** 2026-12-23

## Contexto

A interface precisa ser responsiva, acessível, com identidade visual própria (monocromática e minimalista), estados vazios/erro/permissão bem definidos e reaproveitamento parcial para mobile no futuro.

## Decisão

Usar React 19, TypeScript em modo `strict` e Vite 8 no app `apps/desktop`. Testes de componentes e utilitários usam Vitest + Testing Library. O lint usa ESLint 10 com `typescript-eslint`; o TypeScript está fixado em `~6.0.3` enquanto o `typescript-eslint` não suporta a API do TypeScript 7.

## Consequências

- Build rápido e HMR no desenvolvimento Tauri.
- O frontend não contém regras de negócio: apenas formata estado recebido e reage a eventos.
- O relógio da interface relê o relógio do sistema a cada tick; não incrementa segundos artificialmente.
- Ao atualizar TypeScript/ESLint, verificar compatibilidade de peers antes de subir a versão.
