# Testes de integração

Este crate (`klok-integration-tests`) reúne testes que atravessam domínio e aplicação usando adaptadores falsos determinísticos.

- `tests/first_milestone.rs` — primeiro marco verificável do roadmap: cria um alarme recorrente, calcula a próxima ocorrência com `FakeClock`, persiste antes de agendar e comprova que a mesma ocorrência não pode ser disparada duas vezes.

Testes com adaptadores reais (SQLite, áudio, scheduler nativo) entram nas fases seguintes.
