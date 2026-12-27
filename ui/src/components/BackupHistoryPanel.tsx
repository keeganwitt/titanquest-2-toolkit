import type { BackupEntry } from "../types";

interface Props {
  backups: BackupEntry[];
  gameRunning: boolean;
  busy: boolean;
  onCreateBackup: () => Promise<void>;
  onRestoreBackup: (backupId: string) => Promise<void>;
}

export function BackupHistoryPanel({
  backups,
  gameRunning,
  busy,
  onCreateBackup,
  onRestoreBackup,
}: Props) {
  return (
    <section className="card">
      <div className="card-header">
        <h2 className="card-title">Dated Backup History ({backups.length})</h2>
        <button
          type="button"
          className="secondary"
          disabled={busy}
          onClick={onCreateBackup}
        >
          + Create Snapshot Now
        </button>
      </div>

      {backups.length === 0 ? (
        <div className="empty-state">
          No snapshots recorded for this character yet. Every edit or rename automatically creates a dated backup first.
        </div>
      ) : (
        <div className="backup-list">
          {backups.map((b) => (
            <div key={b.backup_id} className="backup-row">
              <div>
                <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                  <strong>{b.backup_id}</strong>
                  <span className="pill gold">{b.reason}</span>
                </div>
                <div style={{ fontSize: 12, color: "var(--text-muted)", marginTop: 4 }}>
                  {b.created_at} · {b.files.length} files ({b.files.join(", ")})
                </div>
              </div>
              <button
                type="button"
                className="danger"
                disabled={busy || gameRunning}
                onClick={() => onRestoreBackup(b.backup_id)}
              >
                Restore
              </button>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
