# Desempenho, memória e ciclo de vida

Este documento registra o orçamento de smoke, o procedimento de medição e a linha de base do Klok 1.0.0. Os números são indicativos: WebViewGTK/WebView2, drivers gráficos, compositor e hardware alteram bastante o consumo ocioso.

## Orçamento de smoke

| Métrica | Meta aspiracional | Limite de smoke (`KLOK_PERF_STRICT=1`) |
|---|---|---|
| CPU ociosa (app + WebKit, sem áudio) | < 2% de um núcleo em sessão com aceleração gráfica | ≤ 10% de um núcleo (máximo por amostra) |
| RSS total em repouso | estável | crescimento pico ≤ 16 MiB após warm-up |
| Threads/FDs | estáveis | observar tendência; sem crescimento contínuo |
| Inicialização | janela utilizável em poucos segundos | sem crash/timeout na abertura |

O limite de smoke é deliberadamente folgado para runners/VDI sem GPU; a meta de 2% deve ser avaliada na matriz manual de hardware. O relógio global foi ajustado de 4 Hz para 1 Hz na Fase 7 justamente para reduzir repinturas ociosas do WebView.

## Procedimento automatizado

`scripts/perf-smoke.sh` inicia o binário release real com `XDG_DATA_HOME`, `XDG_CONFIG_HOME` e `XDG_CACHE_HOME` isolados em um diretório temporário (não toca no banco, autostart, units ou configurações do usuário), aguarda o warm-up e amostra a **árvore de processos** (Klok + `WebKitWebProcess` + `WebKitNetworkProcess`):

- CPU: `utime + stime` de `/proc/<pid>/stat` convertidos em `%` de um núcleo;
- memória: soma de `VmRSS` de `/proc/<pid>/status` (MiB);
- threads e descritores abertos (`/proc/<pid>/fd`).

```bash
# build release
pnpm tauri build --no-bundle

# smoke curto (45 s)
KLOK_PERF_SECONDS=45 KLOK_PERF_WARMUP=15 KLOK_PERF_INTERVAL=3 \
  scripts/perf-smoke.sh

# smoke de release (5 min) com limite estrito
KLOK_PERF_SECONDS=300 KLOK_PERF_WARMUP=15 KLOK_PERF_INTERVAL=5 \
  KLOK_PERF_STRICT=1 scripts/perf-smoke.sh
```

Saídas em `artifacts/perf/` (ignorado pelo Git): CSV por amostra, log do processo e resumo `.txt`.

Para medir cenários ativos, abrir o app manualmente com um alarme tocando ou timer em execução e usar o mesmo roteiro de amostragem; registrar separadamente.

## Linha de base registrada (1.0.0)

Medição de 2026-12-24, binário release `target/release/klok-tauri`:

| Item | Valor |
|---|---|
| Ambiente | Manjaro Linux, kernel 7.3.4-3 x86_64, sessão Wayland/Hyprland, sem GPU dedicada no teste |
| Janela | Dashboard do relógio aberto, sem áudio, banco novo em sandbox XDG |
| Warm-up / duração / intervalo | 15 s / 45 s / 3 s (14 amostras) |
| CPU média (um núcleo) | **3,29%** |
| CPU máxima por amostra | **4,67%** |
| RSS primeira → última amostra | 416,3 → 422,7 MiB (+6,4 MiB) |
| RSS pico | 423,0 MiB (+6,7 MiB sobre a primeira) |
| Threads máximas | 82 |
| FDs abertos máximos | 110 |

Observações:

- A maior parte do RSS e do CPU vem do processo `WebKitWebProcess` (renderização da SPA), não do núcleo Rust; o processo `klok-tauri` ficou abaixo de 1% de CPU e poucos MiB.
- O pequeno crescimento de RSS no início reflete cache/warm-up do WebKit e do banco; em execuções de 30 s anteriores o RSS ficou entre ~398 e ~408 MiB com oscilação, sem tendência monotônica. O smoke de 5 min (`KLOK_PERF_SECONDS=300`) é o critério de release para confirmar estabilidade.
- A meta aspiracional de < 2% não foi atingida nesta sessão sem aceleração gráfica dedicada (3,29% médio). O limite de smoke (≤ 10% e ≤ 16 MiB) foi cumprido com folga. Reavaliar em Windows 11 e em Linux com GPU/PipeWire na matriz manual.

## Ciclo de vida e vazamentos

Cobertura automatizada existente:

- `tests/integration/tests/phase5_scheduler.rs` e testes de `klok-platform`: salto de relógio, timezone/DST, snooze, boot, ocorrências órfãs, `firing` recuperado, worker do fallback em processo e units systemd.
- Testes de backup (`phase7_backup.rs`): rollback transacional e rejeição de importações inválidas sem alterar dados.
- E2E Playwright: navegação repetida entre todas as seções, abertura/fechamento de modal, preview, timer concluído, importação de backup e layout estreito.

Verificação manual de estabilidade (ver `MANUAL_TEST_CHECKLIST.md` §7):

1. Rodar o smoke de 5 min ocioso e arquivar CSV/resumo.
2. Repetir com alarme tocando e com timer em execução.
3. Abrir/fechar janela, alternar seções, tocar preview e deixar 15 min; confirmar RSS estável (sem crescimento contínuo) e FDs/threads sem vazamento.
4. Repetir após suspender/retomar e após trocar timezone/relógio.
