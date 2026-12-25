import { expect, test, type Page } from "@playwright/test";

import { installTauriMock } from "./fixtures/tauri-mock";

test.beforeEach(async ({ page }) => {
  await page.addInitScript(installTauriMock);
  await page.goto("/");
  await expect(page.getByTestId("clock-time")).toBeVisible();
});

async function openSection(page: Page, label: string) {
  const nav = page.getByRole("navigation", { name: "Seções do Klok" });
  await nav.getByRole("button", { name: label, exact: true }).click();
}

async function waitForAppListeners(page: Page) {
  await expect
    .poll(() => page.evaluate(() => window.__KLOK_E2E__.listenerCount("alarm://ringing")))
    .toBe(1);
  await expect
    .poll(() => page.evaluate(() => window.__KLOK_E2E__.listenerCount("timer://completed")))
    .toBe(1);
}

test("boots the clock dashboard and navigates through all sections", async ({ page }) => {
  await expect(page.getByText("Acordar", { exact: true })).toBeVisible();
  await expect(page.getByRole("navigation", { name: "Seções do Klok" })).toBeVisible();

  const expectedSections: Array<[string, string]> = [
    ["Alarmes", "Alarmes"],
    ["Timer", "Timer"],
    ["Cronômetro", "Cronômetro"],
    ["Biblioteca", "Biblioteca"],
    ["Ajustes", "Ajustes"],
  ];

  for (const [navLabel, heading] of expectedSections) {
    await openSection(page, navLabel);
    await expect(page.getByRole("heading", { level: 1, name: heading })).toBeVisible();
    await expect(
      page
        .getByRole("navigation", { name: "Seções do Klok" })
        .getByRole("button", { name: navLabel, exact: true }),
    ).toHaveAttribute("aria-current", "page");
  }

  await openSection(page, "Relógio");
  await expect(page.getByTestId("clock-time")).toBeVisible();
});

test("creates, toggles and deletes an alarm through the modal editor", async ({ page }) => {
  await openSection(page, "Alarmes");
  await page.getByRole("button", { name: "Novo alarme" }).click();

  const dialog = page.getByRole("dialog", { name: "Novo alarme" });
  await expect(dialog).toBeVisible();
  const titleInput = dialog.getByLabel("Título (opcional)");
  await titleInput.fill("Reunião de equipe");
  // The clock ticks every second; the editor must keep focus and values.
  await page.waitForTimeout(1_200);
  await expect(titleInput).toBeFocused();
  await titleInput.press("End");
  await titleInput.pressSequentially("!");
  await expect(titleInput).toHaveValue("Reunião de equipe!");
  await titleInput.fill("Reunião de equipe");
  await dialog.getByLabel("Fade-in").selectOption({ label: "3 segundos" });
  await page.waitForTimeout(1_100);
  await expect(dialog.getByLabel("Fade-in")).toHaveValue("3000");
  await dialog.getByLabel("Horário").fill("08:45");
  await dialog.getByLabel("Soneca (minutos)").fill("12");
  await dialog.getByRole("button", { name: "Salvar alarme" }).click();

  await expect(dialog).toBeHidden();
  const card = page.locator(".alarm-card", { hasText: "Reunião de equipe" });
  await expect(card).toBeVisible();
  await expect(card.getByText("08:45")).toBeVisible();
  await expect(card.getByText(/Soneca 12 min/)).toBeVisible();

  const saveCall = await page.evaluate(() =>
    window.__KLOK_E2E__.calls().find((call) => call.command === "alarm_save"),
  );
  expect(saveCall?.args.input).toMatchObject({
    title: "Reunião de equipe",
    localTime: "08:45",
    snoozeMinutes: 12,
    enabled: true,
  });

  await card.locator("label.toggle").click();
  await expect(card.getByText("Inativo", { exact: true })).toBeVisible();
  await expect
    .poll(() =>
      page.evaluate(() =>
        window.__KLOK_E2E__.calls().some((call) => call.command === "alarm_set_enabled"),
      ),
    )
    .toBe(true);

  await card.getByRole("button", { name: "Excluir alarme" }).click();
  const confirm = page.getByRole("alertdialog", { name: "Excluir alarme" });
  await expect(confirm).toBeVisible();
  expect(
    await page.evaluate(() =>
      window.__KLOK_E2E__.calls().some((call) => call.command === "alarm_delete"),
    ),
  ).toBe(false);

  await confirm.getByRole("button", { name: "Cancelar" }).click();
  await expect(confirm).toBeHidden();
  await expect(card).toBeVisible();

  await card.getByRole("button", { name: "Excluir alarme" }).click();
  await expect(confirm).toBeVisible();
  await confirm.getByRole("button", { name: "Excluir alarme" }).click();
  await expect(card).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "Acordar" })).toBeVisible();
});

test("shows the ringing overlay and snoozes the active alarm", async ({ page }) => {
  await waitForAppListeners(page);
  await page.evaluate(() => window.__KLOK_E2E__.pushActiveAlarm());

  const overlay = page.getByRole("alertdialog", { name: "Alarme tocando" });
  await expect(overlay).toBeVisible();
  await expect(overlay.getByRole("heading", { name: "Acordar" })).toBeVisible();
  await expect(overlay.getByTestId("ringing-time")).toHaveText("07:00");

  await overlay.getByRole("slider").fill("40");
  await expect
    .poll(() =>
      page.evaluate(() =>
        window.__KLOK_E2E__.calls().some((call) => call.command === "audio_set_alarm_volume"),
      ),
    )
    .toBe(true);

  await overlay.getByRole("button", { name: "Soneca 9 min" }).click();
  await expect(overlay).toBeHidden();
  const snoozeCall = await page.evaluate(() =>
    window.__KLOK_E2E__.calls().find((call) => call.command === "alarm_snooze"),
  );
  expect(snoozeCall?.args).toMatchObject({ minutes: 9 });
});

test("filters and previews the local library, imports files and edits playlists", async ({ page }) => {
  await openSection(page, "Biblioteca");
  const files = page.getByRole("region", { name: "Arquivos da biblioteca" });
  await expect(files.getByRole("heading", { name: "Sino da manhã" })).toBeVisible();
  await expect(files.getByRole("heading", { name: "Chuva suave" })).toBeVisible();

  await page.getByRole("searchbox", { name: "Buscar na biblioteca" }).fill("chuva");
  await expect(files.getByText("1 de 2 faixa(s)")).toBeVisible();
  await expect(files.getByRole("heading", { name: "Sino da manhã" })).toHaveCount(0);
  await page.getByRole("searchbox", { name: "Buscar na biblioteca" }).fill("");

  await files
    .locator(".media-row", { hasText: "Sino da manhã" })
    .getByRole("button", { name: "Pré-escutar faixa" })
    .click();
  const previewBar = page.getByRole("region", { name: "Pré-escuta ativa" });
  await expect(previewBar).toBeVisible();
  await expect(previewBar.getByText("sino-da-manha.wav")).toBeVisible();
  await previewBar.getByRole("button", { name: "Parar pré-escuta" }).click();
  await expect(previewBar).toHaveCount(0);

  await page.evaluate(() =>
    window.__KLOK_E2E__.setNextOpen(["/home/demo/Música/novo-tom.wav"]),
  );
  await page.getByRole("button", { name: "Adicionar arquivos" }).click();
  await expect(page.getByRole("status").filter({ hasText: "Importação concluída" })).toBeVisible();
  await expect(files.getByRole("heading", { name: "novo-tom" })).toBeVisible();

  await page.getByLabel("Nova playlist").fill("Foco");
  await page.locator("form.playlist-create").getByRole("button", { name: "Criar" }).click();
  const playlistCard = page.locator(".playlist-card", { hasText: "Foco" });
  await expect(playlistCard).toBeVisible();
  await playlistCard.getByLabel("Adicionar faixa à playlist Foco").selectOption({ label: "Sino da manhã" });
  await expect(playlistCard.getByText("1 faixa", { exact: true })).toBeVisible();
  await expect(playlistCard.getByText("Sino da manhã")).toBeVisible();
});

test("creates a timer, handles completion events and clears the alert on stop or delete", async ({
  page,
}) => {
  await waitForAppListeners(page);
  await openSection(page, "Timer");
  await page.getByRole("button", { name: "1 min", exact: true }).click();
  await page.getByRole("button", { name: "Criar e iniciar" }).click();

  const timerCard = page.locator(".timer-card").first();
  await expect(timerCard).toBeVisible();
  await expect(timerCard.getByText("Em execução", { exact: true })).toBeVisible();
  const timerId = await timerCard.getByTestId(/^timer-remaining-/).getAttribute("data-testid");
  expect(timerId).toBeTruthy();
  const id = timerId!.replace("timer-remaining-", "");

  await page.evaluate((timer) => window.__KLOK_E2E__.completeTimer(timer), id);
  const banner = page.getByRole("alert").filter({ hasText: "Timer concluído." });
  await expect(banner).toBeVisible();
  await timerCard.getByRole("button", { name: "Parar alerta" }).click();
  await expect(banner).toHaveCount(0);
  await expect(timerCard.getByText("Cancelado", { exact: true })).toBeVisible();
  await expect
    .poll(() =>
      page.evaluate(() =>
        window.__KLOK_E2E__.calls().some((call) => call.command === "timer_stop_alert"),
      ),
    )
    .toBe(true);

  await page.getByRole("button", { name: "1 min", exact: true }).click();
  await page.getByRole("button", { name: "Criar e iniciar" }).click();
  const runningCard = page.locator(".timer-card", { hasText: "Em execução" });
  await expect(runningCard).toBeVisible();
  const secondTimerId = await runningCard
    .getByTestId(/^timer-remaining-/)
    .getAttribute("data-testid");
  expect(secondTimerId).toBeTruthy();
  const secondId = secondTimerId!.replace("timer-remaining-", "");
  const secondCard = page.locator(".timer-card", {
    has: page.getByTestId(`timer-remaining-${secondId}`),
  });
  await page.evaluate((timer) => window.__KLOK_E2E__.completeTimer(timer), secondId);
  await expect(banner).toBeVisible();
  await secondCard.getByRole("button", { name: "Excluir timer" }).click();
  await expect(banner).toHaveCount(0);
  await expect(secondCard).toHaveCount(0);
  await expect
    .poll(() =>
      page.evaluate(
        (id) =>
          window.__KLOK_E2E__.calls().some(
            (call) => call.command === "timer_delete" && call.args.id === id,
          ),
        secondId,
      ),
    )
    .toBe(true);
});

test("runs the stopwatch with laps and reset", async ({ page }) => {
  await openSection(page, "Cronômetro");
  await page.getByRole("button", { name: "Iniciar" }).click();
  await expect(page.getByText("Em execução")).toBeVisible();
  await page.getByRole("button", { name: "Registrar volta" }).click();
  await expect(page.getByRole("region", { name: "Voltas" }).getByText("1 registrada(s)")).toBeVisible();
  await page.getByRole("button", { name: "Pausar" }).click();
  await expect(page.getByRole("button", { name: "Retomar" })).toBeVisible();
  await page.getByRole("button", { name: "Resetar" }).click();
  await expect(page.getByRole("button", { name: "Iniciar" })).toBeVisible();
});

test("persists settings, exports and imports a confirmed backup and surfaces errors", async ({
  page,
}) => {
  await openSection(page, "Ajustes");

  const devices = page.getByRole("region", { name: "Lista de dispositivos de saída" });
  await expect(devices).toBeVisible();
  await expect(devices.getByText("Alto-falantes internos")).toBeVisible();
  await expect(devices.getByText("Saída HDMI")).toBeVisible();
  await expect(page.getByText("Dispositivos de saída · 2")).toBeVisible();

  const mainScroll = await page.locator("main#main-content").evaluate((element) => {
    element.scrollTop = element.scrollHeight;
    return {
      clientHeight: element.clientHeight,
      scrollHeight: element.scrollHeight,
      scrollTop: element.scrollTop,
    };
  });
  expect(mainScroll.scrollHeight).toBeGreaterThan(mainScroll.clientHeight);
  expect(mainScroll.scrollTop).toBeGreaterThan(0);
  await page.locator("main#main-content").evaluate((element) => {
    element.scrollTop = 0;
  });

  const secondsToggle = page.getByRole("switch", { name: "Exibir segundos" });
  await expect(secondsToggle).toBeChecked();
  await page.getByText("Exibir segundos", { exact: true }).click();
  await expect(secondsToggle).not.toBeChecked();
  await expect
    .poll(() =>
      page.evaluate(() =>
        window.__KLOK_E2E__.calls().some(
          (call) =>
            call.command === "settings_set" &&
            call.args.key === "clock.showSeconds" &&
            call.args.value === false,
        ),
      ),
    )
    .toBe(true);

  const autostart = page.getByRole("switch", { name: "Iniciar com o sistema" });
  await expect(autostart).not.toBeChecked();
  await page.getByText("Iniciar com o sistema", { exact: true }).click();
  await expect(autostart).toBeChecked();
  await expect(page.getByRole("status").filter({ hasText: "Inicialização automática ativada" })).toBeVisible();

  await page.evaluate(() => window.__KLOK_E2E__.setNextSave("/home/demo/klok-backup.json"));
  await page.getByRole("button", { name: "Exportar backup…" }).click();
  await expect(
    page.getByRole("status").filter({ hasText: "Backup exportado em /home/demo/klok-backup.json" }),
  ).toBeVisible();

  await page.evaluate(() => window.__KLOK_E2E__.setNextOpen("/home/demo/klok-backup.json"));
  await page.getByRole("button", { name: "Importar backup…" }).click();
  const confirm = page.getByRole("alertdialog", { name: "Confirmar importação" });
  await expect(confirm).toBeVisible();
  await expect(confirm.getByText("/home/demo/klok-backup.json")).toBeVisible();
  await expect
    .poll(() =>
      page.evaluate(() =>
        window.__KLOK_E2E__.calls().some((call) => call.command === "backup_import"),
      ),
    )
    .toBe(false);

  await confirm.getByRole("button", { name: "Confirmar importação" }).click();
  await expect(confirm).toBeHidden();
  await expect(page.getByRole("status").filter({ hasText: /Backup importado:/ })).toBeVisible();

  await openSection(page, "Alarmes");
  await expect(page.getByRole("heading", { name: "Importado" })).toBeVisible();

  await openSection(page, "Ajustes");
  await page.evaluate(() =>
    window.__KLOK_E2E__.failNext("settings_set", "Falha simulada ao gravar ajuste."),
  );
  await page.getByText("Formato 24 horas", { exact: true }).click();
  await expect(page.locator(".inline-error")).toContainText("Falha simulada ao gravar ajuste.");
});

test("keeps keyboard access, reduced motion and narrow layout usable", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.setViewportSize({ width: 760, height: 620 });
  await page.keyboard.press("Tab");
  await expect(page.getByRole("link", { name: "Pular para o conteúdo" })).toBeFocused();

  for (const section of ["Alarmes", "Timer", "Cronômetro", "Biblioteca", "Ajustes", "Relógio"]) {
    await openSection(page, section);
    await expect(page.locator("main#main-content")).toBeVisible();
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth,
    );
    expect(overflow).toBeLessThanOrEqual(1);
  }

  const motion = await page.evaluate(() => {
    const probe = document.createElement("div");
    probe.className = "alarm-overlay";
    document.body.append(probe);
    const duration = getComputedStyle(probe).animationDuration;
    probe.remove();
    return duration;
  });
  // Reduced motion should collapse long decorative animations to near-zero.
  expect(Number.parseFloat(motion)).toBeLessThanOrEqual(0.001);
});
