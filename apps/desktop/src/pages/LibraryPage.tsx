import { useEffect, useMemo, useState, type FormEvent } from "react";

import {
  Badge,
  Button,
  EmptyState,
  ErrorBanner,
  Field,
  Icon,
  IconButton,
  LoadingState,
  SectionHeader,
} from "../components/Ui";
import {
  addPlaylistItem,
  createPlaylist,
  deleteMedia,
  deletePlaylist,
  errorMessage,
  importMedia,
  onScanProgress,
  pickAudioFile,
  pickAudioFiles,
  pickDirectory,
  previewMedia,
  refreshMediaAvailability,
  relinkMedia,
  removePlaylistItem,
  renamePlaylist,
  reorderPlaylist,
  stopPreview,
  type AudioStateDto,
  type MediaDto,
  type PlaylistDto,
  type ScanProgressDto,
  type ScanSummaryDto,
} from "../lib/api";
import { availabilityLabel, formatMediaDuration, whereLabel } from "../lib/format";

interface LibraryPageProps {
  media: MediaDto[];
  playlists: PlaylistDto[];
  audio: AudioStateDto | null;
  loading: boolean;
  error: string | null;
  previewVolume: number;
  onReload: () => Promise<void>;
  onAudioChanged: () => void;
}

function mediaTitle(item: MediaDto): string {
  if (item.title) return item.title;
  const name = item.path.split(/[\\/]/).pop();
  return name || "Faixa sem título";
}

function phaseLabel(phase: ScanProgressDto["phase"]): string {
  switch (phase) {
    case "discovering":
      return "Descobrindo arquivos…";
    case "probing":
      return "Lendo metadados e duração…";
    default:
      return "Concluído";
  }
}

export function LibraryPage({
  media,
  playlists,
  audio,
  loading,
  error,
  previewVolume,
  onReload,
  onAudioChanged,
}: LibraryPageProps) {
  const [query, setQuery] = useState("");
  const [actionError, setActionError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [importing, setImporting] = useState(false);
  const [progress, setProgress] = useState<ScanProgressDto | null>(null);
  const [summary, setSummary] = useState<ScanSummaryDto | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [playlistName, setPlaylistName] = useState("");
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameValue, setRenameValue] = useState("");
  const [previewBusyId, setPreviewBusyId] = useState<string | null>(null);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void onScanProgress((payload) => {
      if (!disposed) setProgress(payload);
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const mediaById = useMemo(() => {
    const map = new Map<string, MediaDto>();
    for (const item of media) map.set(item.id, item);
    return map;
  }, [media]);

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    const sorted = [...media].sort((a, b) =>
      mediaTitle(a).localeCompare(mediaTitle(b), "pt-BR", { sensitivity: "base" }),
    );
    if (!needle) return sorted;
    return sorted.filter((item) =>
      [item.title, item.artist, item.album, item.path]
        .filter(Boolean)
        .some((value) => (value as string).toLowerCase().includes(needle)),
    );
  }, [media, query]);

  const runImport = async (paths: string[]) => {
    if (paths.length === 0) return;
    setActionError(null);
    setNotice(null);
    setSummary(null);
    setProgress(null);
    setImporting(true);
    try {
      const result = await importMedia(paths);
      setSummary(result);
      setNotice(
        `Importação concluída: ${result.imported} novo(s), ${result.updated} atualizado(s), ${result.skipped} sem alteração, ${result.failed} com falha.`,
      );
      await onReload();
    } catch (caught) {
      setActionError(errorMessage(caught));
    } finally {
      setImporting(false);
    }
  };

  const addFiles = async () => {
    try {
      const paths = await pickAudioFiles();
      await runImport(paths);
    } catch (caught) {
      setActionError(errorMessage(caught));
    }
  };

  const addFolder = async () => {
    try {
      const path = await pickDirectory();
      if (path) await runImport([path]);
    } catch (caught) {
      setActionError(errorMessage(caught));
    }
  };

  const refreshAvailability = async () => {
    setActionError(null);
    setNotice(null);
    setRefreshing(true);
    try {
      const report = await refreshMediaAvailability();
      setNotice(
        `Disponibilidade verificada: ${report.checked} arquivo(s), ${report.available} disponível(is), ${report.missing} ausente(s), ${report.unreadable} sem permissão.`,
      );
      await onReload();
    } catch (caught) {
      setActionError(errorMessage(caught));
    } finally {
      setRefreshing(false);
    }
  };

  const togglePreview = async (item: MediaDto) => {
    setActionError(null);
    setPreviewBusyId(item.id);
    try {
      if (audio?.preview?.path === item.path) {
        await stopPreview();
      } else {
        await previewMedia(item.id, previewVolume);
      }
      onAudioChanged();
    } catch (caught) {
      setActionError(errorMessage(caught));
    } finally {
      setPreviewBusyId(null);
    }
  };

  const stopCurrentPreview = async () => {
    setActionError(null);
    try {
      await stopPreview();
      onAudioChanged();
    } catch (caught) {
      setActionError(errorMessage(caught));
    }
  };

  const removeMedia = async (item: MediaDto) => {
    if (
      !window.confirm(
        `Remover “${mediaTitle(item)}” da biblioteca? O arquivo original no disco não será apagado.`,
      )
    ) {
      return;
    }
    setActionError(null);
    setBusyId(item.id);
    try {
      await deleteMedia(item.id);
      if (audio?.preview?.path === item.path) await stopPreview();
      await onReload();
      onAudioChanged();
    } catch (caught) {
      setActionError(errorMessage(caught));
    } finally {
      setBusyId(null);
    }
  };

  const relink = async (item: MediaDto) => {
    setActionError(null);
    try {
      const path = await pickAudioFile("Selecionar novo arquivo para religar");
      if (!path) return;
      setBusyId(item.id);
      await relinkMedia(item.id, path);
      setNotice(`“${mediaTitle(item)}” foi religado ao novo arquivo.`);
      await onReload();
    } catch (caught) {
      setActionError(errorMessage(caught));
    } finally {
      setBusyId(null);
    }
  };

  const createNewPlaylist = async (event: FormEvent) => {
    event.preventDefault();
    setActionError(null);
    if (!playlistName.trim()) {
      setActionError("Informe um nome para a playlist.");
      return;
    }
    try {
      await createPlaylist(playlistName.trim());
      setPlaylistName("");
      await onReload();
    } catch (caught) {
      setActionError(errorMessage(caught));
    }
  };

  const saveRename = async (playlist: PlaylistDto) => {
    setActionError(null);
    if (!renameValue.trim()) {
      setActionError("O nome da playlist não pode ficar vazio.");
      return;
    }
    try {
      await renamePlaylist(playlist.id, renameValue.trim());
      setRenamingId(null);
      setRenameValue("");
      await onReload();
    } catch (caught) {
      setActionError(errorMessage(caught));
    }
  };

  const removePlaylist = async (playlist: PlaylistDto) => {
    if (
      !window.confirm(
        `Excluir a playlist “${playlist.name}”? As faixas continuam na biblioteca e os arquivos não são apagados.`,
      )
    ) {
      return;
    }
    setActionError(null);
    try {
      await deletePlaylist(playlist.id);
      await onReload();
    } catch (caught) {
      setActionError(errorMessage(caught));
    }
  };

  const addItem = async (playlist: PlaylistDto, mediaId: string) => {
    if (!mediaId) return;
    setActionError(null);
    try {
      await addPlaylistItem(playlist.id, mediaId);
      await onReload();
    } catch (caught) {
      setActionError(errorMessage(caught));
    }
  };

  const removeItem = async (playlist: PlaylistDto, mediaId: string) => {
    setActionError(null);
    try {
      await removePlaylistItem(playlist.id, mediaId);
      await onReload();
    } catch (caught) {
      setActionError(errorMessage(caught));
    }
  };

  const moveItem = async (playlist: PlaylistDto, index: number, direction: -1 | 1) => {
    const target = index + direction;
    if (target < 0 || target >= playlist.items.length) return;
    const items = [...playlist.items];
    const [moved] = items.splice(index, 1);
    if (moved === undefined) return;
    items.splice(target, 0, moved);
    setActionError(null);
    try {
      await reorderPlaylist(playlist.id, items);
      await onReload();
    } catch (caught) {
      setActionError(errorMessage(caught));
    }
  };

  const previewedPath = audio?.preview?.path ?? null;
  const previewName = previewedPath ? previewedPath.split(/[\\/]/).pop() : null;

  return (
    <div className="page">
      <SectionHeader
        eyebrow="Biblioteca"
        title="Seus sons, somente no seu computador"
        description="Importe arquivos ou pastas locais, organize playlists e pré-escute antes de escolher o som de um alarme."
        actions={
          <>
            <Button variant="primary" icon="plus" disabled={importing} onClick={() => void addFiles()}>
              Adicionar arquivos
            </Button>
            <Button variant="secondary" icon="folder" disabled={importing} onClick={() => void addFolder()}>
              Adicionar pasta
            </Button>
            <Button
              variant="ghost"
              icon="refresh"
              disabled={refreshing || importing}
              onClick={() => void refreshAvailability()}
            >
              {refreshing ? "Verificando…" : "Verificar disponibilidade"}
            </Button>
          </>
        }
      />

      {error ? <ErrorBanner message={error} onRetry={() => void onReload()} /> : null}
      {actionError ? (
        <div className="inline-error" role="alert">
          {actionError}
        </div>
      ) : null}
      {notice ? (
        <div className="notice notice--info" role="status">
          <Icon name="check" size={18} />
          <p>{notice}</p>
        </div>
      ) : null}

      {importing || progress ? (
        <section className="panel scan-panel" aria-label="Progresso da importação">
          <div className="scan-panel__head">
            <div>
              <strong>{progress ? phaseLabel(progress.phase) : "Preparando importação…"}</strong>
              {progress?.currentPath ? (
                <p className="muted">Processando {whereLabel(progress.currentPath)}</p>
              ) : null}
            </div>
            {progress ? (
              <span className="muted">
                {progress.totalFiles
                  ? `${progress.processedFiles}/${progress.totalFiles} arquivos`
                  : `${progress.rootsCompleted}/${progress.rootsTotal} origem(ns)`}
              </span>
            ) : null}
          </div>
          <div
            className="progress"
            role="progressbar"
            aria-label="Progresso da importação"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={
              progress?.totalFiles
                ? Math.round((progress.processedFiles / Math.max(1, progress.totalFiles)) * 100)
                : progress?.phase === "completed"
                  ? 100
                  : 10
            }
          >
            <span
              style={{
                width: `${
                  progress?.totalFiles
                    ? Math.round((progress.processedFiles / Math.max(1, progress.totalFiles)) * 100)
                    : progress?.phase === "completed"
                      ? 100
                      : 10
                }%`,
              }}
            />
          </div>
          {progress ? (
            <p className="scan-panel__stats">
              {progress.imported} novos · {progress.updated} atualizados · {progress.skipped}{" "}
              ignorados · {progress.failed} falhas
            </p>
          ) : null}
          {!importing && summary ? (
            <Button variant="ghost" onClick={() => setProgress(null)}>
              Fechar resumo
            </Button>
          ) : null}
        </section>
      ) : null}

      {audio?.preview ? (
        <section className="preview-bar" aria-label="Pré-escuta ativa">
          <div className="preview-bar__info">
            <span className="preview-bar__pulse" aria-hidden="true" />
            <Icon name="music" size={18} />
            <div>
              <strong>Pré-escuta</strong>
              <p>{previewName}</p>
            </div>
          </div>
          <Button variant="secondary" icon="stop" onClick={() => void stopCurrentPreview()}>
            Parar pré-escuta
          </Button>
        </section>
      ) : null}

      <section className="library-section" aria-label="Arquivos da biblioteca">
        <div className="library-toolbar">
          <div className="search-field">
            <Icon name="search" size={17} />
            <input
              type="search"
              className="input input--search"
              placeholder="Buscar por título, artista, álbum ou caminho"
              aria-label="Buscar na biblioteca"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
            />
          </div>
          <span className="muted">
            {filtered.length} de {media.length} faixa(s)
          </span>
        </div>

        {loading && media.length === 0 ? (
          <LoadingState label="Carregando biblioteca…" />
        ) : media.length === 0 ? (
          <EmptyState
            icon="music"
            title="Sua biblioteca está vazia"
            description="Adicione arquivos WAV, MP3, FLAC ou OGG do seu computador. O Klok apenas indexa referências e nunca move nem apaga seus arquivos."
            action={
              <Button variant="primary" icon="plus" onClick={() => void addFiles()}>
                Adicionar arquivos
              </Button>
            }
          />
        ) : filtered.length === 0 ? (
          <EmptyState
            icon="search"
            title="Nenhuma faixa encontrada"
            description={`Nada corresponde a “${query}”. Tente outro termo de busca.`}
            action={
              <Button variant="secondary" onClick={() => setQuery("")}>
                Limpar busca
              </Button>
            }
          />
        ) : (
          <ul className="media-list">
            {filtered.map((item) => {
              const isPreviewing = previewedPath === item.path;
              const unavailable = item.availability !== "available";
              const busy = busyId === item.id || previewBusyId === item.id;
              return (
                <li key={item.id} className={`media-row ${unavailable ? "media-row--unavailable" : ""}`}>
                  <div className="media-row__icon">
                    <Icon name="music" size={19} />
                  </div>
                  <div className="media-row__info">
                    <h3>{mediaTitle(item)}</h3>
                    <p className="media-row__meta">
                      {[item.artist, item.album].filter(Boolean).join(" · ") || "Sem metadados"}
                    </p>
                    <p className="media-row__path" title={item.path}>
                      {whereLabel(item.path)}
                    </p>
                  </div>
                  <div className="media-row__tags">
                    {item.format ? <Badge tone="neutral">{item.format.toUpperCase()}</Badge> : null}
                    <Badge
                      tone={
                        item.availability === "available"
                          ? "good"
                          : item.availability === "missing"
                            ? "danger"
                            : "warn"
                      }
                    >
                      {availabilityLabel(item.availability)}
                    </Badge>
                    <span className="media-row__duration">{formatMediaDuration(item.durationMs)}</span>
                  </div>
                  <div className="media-row__actions">
                    <IconButton
                      label={isPreviewing ? "Parar pré-escuta" : "Pré-escutar faixa"}
                      icon={isPreviewing ? "stop" : "play"}
                      disabled={busy || item.availability !== "available"}
                      onClick={() => void togglePreview(item)}
                    />
                    {unavailable ? (
                      <Button
                        variant="secondary"
                        icon="folder"
                        disabled={busy}
                        onClick={() => void relink(item)}
                      >
                        Religar…
                      </Button>
                    ) : null}
                    <IconButton
                      label="Remover referência da biblioteca"
                      icon="trash"
                      variant="danger"
                      disabled={busy}
                      onClick={() => void removeMedia(item)}
                    />
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </section>

      <section className="library-section" aria-label="Playlists">
        <div className="library-subheader">
          <div>
            <span className="eyebrow">Playlists</span>
            <h2>Listas locais</h2>
          </div>
          <form className="playlist-create" onSubmit={createNewPlaylist}>
            <Field label="Nova playlist" htmlFor="new-playlist-name">
              <input
                id="new-playlist-name"
                className="input"
                type="text"
                maxLength={80}
                placeholder="Ex.: Foco, Relaxar…"
                value={playlistName}
                onChange={(event) => setPlaylistName(event.target.value)}
              />
            </Field>
            <Button variant="secondary" icon="plus" type="submit">
              Criar
            </Button>
          </form>
        </div>

        {playlists.length === 0 ? (
          <EmptyState
            icon="library"
            title="Nenhuma playlist criada"
            description="Crie uma playlist para organizar faixas da sua biblioteca em uma ordem de reprodução."
          />
        ) : (
          <div className="playlist-grid">
            {playlists.map((playlist) => {
              const availableToAdd = media.filter(
                (item) => item.availability === "available" && !playlist.items.includes(item.id),
              );
              return (
                <article key={playlist.id} className="panel playlist-card">
                  <header className="playlist-card__head">
                    {renamingId === playlist.id ? (
                      <form
                        className="playlist-rename"
                        onSubmit={(event) => {
                          event.preventDefault();
                          void saveRename(playlist);
                        }}
                      >
                        <input
                          className="input"
                          aria-label={`Novo nome para ${playlist.name}`}
                          value={renameValue}
                          onChange={(event) => setRenameValue(event.target.value)}
                          autoFocus
                        />
                        <Button variant="primary" type="submit" icon="check">
                          Salvar
                        </Button>
                        <Button variant="ghost" onClick={() => setRenamingId(null)}>
                          Cancelar
                        </Button>
                      </form>
                    ) : (
                      <>
                        <div>
                          <h3>{playlist.name}</h3>
                          <p className="muted">
                            {playlist.items.length} faixa{playlist.items.length === 1 ? "" : "s"}
                          </p>
                        </div>
                        <div className="playlist-card__actions">
                          <IconButton
                            label={`Renomear playlist ${playlist.name}`}
                            icon="edit"
                            onClick={() => {
                              setRenamingId(playlist.id);
                              setRenameValue(playlist.name);
                            }}
                          />
                          <IconButton
                            label={`Excluir playlist ${playlist.name}`}
                            icon="trash"
                            variant="danger"
                            onClick={() => void removePlaylist(playlist)}
                          />
                        </div>
                      </>
                    )}
                  </header>

                  {playlist.items.length === 0 ? (
                    <p className="muted playlist-card__empty">
                      Playlist vazia. Adicione uma faixa abaixo.
                    </p>
                  ) : (
                    <ol className="playlist-items">
                      {playlist.items.map((mediaId, index) => {
                        const item = mediaById.get(mediaId);
                        const title = item ? mediaTitle(item) : "Faixa removida da biblioteca";
                        const isPreviewing = item ? previewedPath === item.path : false;
                        return (
                          <li key={mediaId} className="playlist-item">
                            <span className="playlist-item__index">{index + 1}</span>
                            <span className="playlist-item__title">
                              {title}
                              {item && item.availability !== "available" ? (
                                <Badge tone="warn">{availabilityLabel(item.availability)}</Badge>
                              ) : null}
                            </span>
                            <div className="playlist-item__actions">
                              <IconButton
                                label={isPreviewing ? `Parar ${title}` : `Pré-escutar ${title}`}
                                icon={isPreviewing ? "stop" : "play"}
                                disabled={!item || item.availability !== "available"}
                                onClick={() => {
                                  if (item) void togglePreview(item);
                                }}
                              />
                              <IconButton
                                label={`Mover ${title} para cima`}
                                icon="chevron"
                                className="icon-btn--up"
                                disabled={index === 0}
                                onClick={() => void moveItem(playlist, index, -1)}
                              />
                              <IconButton
                                label={`Mover ${title} para baixo`}
                                icon="chevron"
                                className="icon-btn--down"
                                disabled={index === playlist.items.length - 1}
                                onClick={() => void moveItem(playlist, index, 1)}
                              />
                              <IconButton
                                label={`Remover ${title} da playlist`}
                                icon="close"
                                variant="danger"
                                onClick={() => void removeItem(playlist, mediaId)}
                              />
                            </div>
                          </li>
                        );
                      })}
                    </ol>
                  )}

                  <footer className="playlist-card__add">
                    <label className="sr-only" htmlFor={`add-${playlist.id}`}>
                      Adicionar faixa à playlist {playlist.name}
                    </label>
                    <select
                      id={`add-${playlist.id}`}
                      className="input"
                      value=""
                      disabled={availableToAdd.length === 0}
                      onChange={(event) => void addItem(playlist, event.target.value)}
                    >
                      <option value="">
                        {availableToAdd.length === 0
                          ? "Todas as faixas disponíveis já estão na playlist"
                          : "Adicionar faixa…"}
                      </option>
                      {availableToAdd.map((item) => (
                        <option key={item.id} value={item.id}>
                          {mediaTitle(item)}
                        </option>
                      ))}
                    </select>
                  </footer>
                </article>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
}

