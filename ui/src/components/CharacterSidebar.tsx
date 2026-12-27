import type { CharacterListItem, WorkspaceStatus } from "../types";

interface Props {
  status: WorkspaceStatus | null;
  characters: CharacterListItem[];
  selectedId: string | null;
  loading: boolean;
  onSelect: (id: string) => void;
  onRefresh: () => void;
  onPickSaveDir: () => void;
  onPickInstallDir: () => void;
}

export function formatPlayTime(seconds: number): string {
  const hrs = Math.floor(seconds / 3600);
  const mins = Math.floor((seconds % 3600) / 60);
  if (hrs > 0) {
    return `${hrs}h ${mins}m`;
  }
  return `${mins}m`;
}

export function CharacterSidebar({
  status,
  characters,
  selectedId,
  loading,
  onSelect,
  onRefresh,
  onPickSaveDir,
  onPickInstallDir,
}: Props) {
  const gameRunning = Boolean(status?.running_process);
  const manifest = status?.manifest;

  return (
    <aside className="sidebar">
      <div className="sidebar-header">
        <div className="brand-row">
          <img src="/icon.png" alt="Titan Quest II Toolkit" className="brand-icon" />
          <div>
            <h1 className="app-title">Titan Quest II</h1>
            <p className="app-subtitle">
              {status?.environment.game_version
                ? `Toolkit · Game v${status.environment.game_version.split("-")[0]}`
                : "Local-First Save & Character Toolkit"}
            </p>
          </div>
        </div>

        <div className="status-pills">
          <span className={`pill ${gameRunning ? "err" : "ok"}`}>
            {gameRunning ? `Locked (${status?.running_process})` : "Safe to Edit"}
          </span>
          {manifest?.present && (
            <span
              className={`pill ${manifest.mismatched_entries.length === 0 ? "aegean" : "err"}`}
              title="Saving.sav CRC32 verification"
            >
              CRC32 {manifest.matched_sav_checksums}/{manifest.total_entries}
            </span>
          )}
          {status && status.localization_entries > 0 && (
            <span className="pill gold" title="Local CSV string tables">
              {status.localization_tables} CSVs
            </span>
          )}
        </div>
      </div>

      <div className="sidebar-actions">
        <button onClick={onRefresh} disabled={loading}>
          Refresh
        </button>
        <button onClick={onPickSaveDir} disabled={loading} title="Choose SaveGames folder">
          Saves…
        </button>
        <button onClick={onPickInstallDir} disabled={loading} title="Choose TQ2 install folder">
          Game…
        </button>
      </div>

      <div className="character-list">
        {characters.length === 0 ? (
          <div className="empty-state">
            {loading ? "Scanning saves…" : "No Titan Quest II characters found."}
          </div>
        ) : (
          characters.map((ch) => (
            <button
              key={ch.id}
              className={`char-card ${ch.id === selectedId ? "selected" : ""}`}
              onClick={() => onSelect(ch.id)}
            >
              {ch.portrait_data_url ? (
                <img src={ch.portrait_data_url} alt={ch.name} className="char-avatar" />
              ) : (
                <div className="char-avatar" />
              )}
              <div className="char-card-meta">
                <div className="char-card-name">{ch.name}</div>
                <div className="char-card-sub">
                  Lv {ch.level} · {ch.mastery_title}
                </div>
                <div className="char-card-foot">
                  <span>{formatPlayTime(ch.play_time_seconds)}</span>
                  <span>UE {ch.engine_version}</span>
                </div>
              </div>
            </button>
          ))
        )}
      </div>

      <div className="sidebar-footer">
        <div className="path-line" title={status?.environment.save_dir ?? ""}>
          Saves: {status?.environment.save_dir ?? "Not found"}
        </div>
        <div className="path-line" title={status?.environment.install_dir ?? ""}>
          Game: {status?.environment.install_dir ?? "Not detected"}
        </div>
      </div>
    </aside>
  );
}
