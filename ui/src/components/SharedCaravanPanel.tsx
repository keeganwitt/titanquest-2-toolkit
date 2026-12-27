import type { CaravanTabSummary, SharedCaravanSummary } from "../types";

interface Props {
  caravan: SharedCaravanSummary | null;
}

function rgbStyle(color: [number, number, number, number] | null): string {
  if (!color) return "var(--gold)";
  const r = Math.round(Math.min(1, Math.max(0, color[0])) * 255);
  const g = Math.round(Math.min(1, Math.max(0, color[1])) * 255);
  const b = Math.round(Math.min(1, Math.max(0, color[2])) * 255);
  return `rgb(${r}, ${g}, ${b})`;
}

function TabList({ title, tabs }: { title: string; tabs: CaravanTabSummary[] }) {
  return (
    <section className="card">
      <div className="card-header">
        <h2 className="card-title">{title}</h2>
        <span className="pill gold">{tabs.length} tabs</span>
      </div>
      {tabs.length === 0 ? (
        <div className="empty-state">No tabs initialized in this caravan yet.</div>
      ) : (
        <div className="item-grid">
          {tabs.map((tab) => (
            <div
              key={`${tab.inventory_index}-${tab.tab_index}`}
              className="item-card"
              style={{ borderLeftColor: rgbStyle(tab.color) }}
            >
              <div className="item-slot-tag">
                <span>Tab #{tab.tab_index + 1}</span>
                <span>Inv {tab.inventory_index}</span>
              </div>
              <div className="item-name">{tab.custom_name}</div>
              <div className="item-asset">
                {tab.icon_asset ?? "Default tab icon"}
              </div>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}

export function SharedCaravanPanel({ caravan }: Props) {
  if (!caravan || !caravan.present) {
    return (
      <div className="card empty-state">
        PublicCrossCharacterSaveData.sav was not found in your SaveGames folder.
      </div>
    );
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <div className="panel-grid">
        <TabList title="Softcore Shared Caravan" tabs={caravan.softcore_tabs} />
        <TabList title="Hardcore Shared Caravan" tabs={caravan.hardcore_tabs} />
      </div>
      {caravan.sha256 && (
        <div className="card" style={{ fontSize: 12, color: "var(--text-muted)" }}>
          Source SHA-256: <code>{caravan.sha256}</code>
        </div>
      )}
    </div>
  );
}
