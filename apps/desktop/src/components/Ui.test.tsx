import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { Modal } from "./Ui";

describe("Modal", () => {
  it("keeps input focus when the parent re-renders with a new onClose", () => {
    const { rerender } = render(
      <Modal title="Editar alarme" onClose={() => undefined}>
        <input aria-label="Título" />
      </Modal>,
    );

    const input = screen.getByLabelText("Título");
    input.focus();
    expect(input).toHaveFocus();

    rerender(
      <Modal title="Editar alarme" onClose={() => undefined}>
        <input aria-label="Título" />
      </Modal>,
    );

    expect(input).toHaveFocus();
  });

  it("uses the latest onClose for Escape and restores focus on unmount", () => {
    const trigger = document.createElement("button");
    document.body.append(trigger);
    trigger.focus();

    const first = vi.fn();
    const latest = vi.fn();
    const { rerender, unmount } = render(
      <Modal title="Teste" onClose={first}>
        <p>Conteúdo</p>
      </Modal>,
    );

    rerender(
      <Modal title="Teste" onClose={latest}>
        <p>Conteúdo</p>
      </Modal>,
    );

    fireEvent.keyDown(window, { key: "Escape" });
    expect(first).not.toHaveBeenCalled();
    expect(latest).toHaveBeenCalledTimes(1);

    unmount();
    expect(trigger).toHaveFocus();
    trigger.remove();
  });

  it("supports alertdialog semantics for destructive confirmations", () => {
    render(
      <Modal title="Excluir alarme" role="alertdialog" onClose={() => undefined}>
        <p>Confirmar?</p>
      </Modal>,
    );

    expect(screen.getByRole("alertdialog", { name: "Excluir alarme" })).toBeInTheDocument();
  });
});
