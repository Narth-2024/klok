# ADR-010 — Identificadores UUID v7

- **Status:** Aceita
- **Data:** 2026-12-23

## Contexto

O roadmap exige escolher um padrão de ID (UUID ou ULID) gerado na aplicação e usá-lo em todo o sistema. IDs ordenáveis no tempo ajudam índices e ordenação por criação.

## Decisão

Usar **UUID v7** gerado na aplicação com o crate `uuid` (feature `v7`), encapsulado em newtypes do domínio (começando por `AlarmId`). Em SQLite, armazenar como `TEXT`. Serializar como string.

## Consequências

- IDs únicos mesmo offline e antes de persistir.
- Ordenação aproximada por instante de criação sem coluna extra.
- Ocorrências de alarme terão identificador determinístico derived de `alarm_id + scheduled_at_utc` (definido na Fase 1) para garantir idempotência.
- Novos IDs (`OccurrenceId`, `MediaId`, `PlaylistId`) seguem o mesmo padrão.
