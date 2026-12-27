import { useEffect, useState } from "react";
import type {
  CharacterDetail,
  DetailedMasteryState,
  MasteryRespecDraft,
  RespecRequest,
} from "../types";

interface Props {
  character: CharacterDetail;
  detailed: DetailedMasteryState | null;
  gameRunning: boolean;
  saving: boolean;
  onApplyRespec: (req: RespecRequest) => Promise<void>;
}

const MASTERY_OPTIONS = [
  { id: "", label: "— Empty Slot —" },
  { id: "earth", label: "Earth" },
  { id: "forge", label: "Forge" },
  { id: "rogue", label: "Rogue" },
  { id: "spirit", label: "Spirit" },
  { id: "storm", label: "Storm" },
  { id: "warfare", label: "Warfare" },
];

export function MasteriesPanel({
  character,
  detailed,
  gameRunning,
  saving,
  onApplyRespec,
}: Props) {
  const [slotMasteries, setSlotMasteries] = useState<Record<number, string>>({});
  const [slotDivinity, setSlotDivinity] = useState<Record<number, number>>({});
  const [activeRanks, setActiveRanks] = useState<Record<number, Record<number, number>>>({});
  const [passiveRanks, setPassiveRanks] = useState<Record<number, Record<number, number>>>({});
  const [activeSubTab, setActiveSubTab] = useState<Record<number, "actives" | "passives">>({});

  useEffect(() => {
    if (!detailed) return;
    const m: Record<number, string> = {};
    const d: Record<number, number> = {};
    const a: Record<number, Record<number, number>> = {};
    const p: Record<number, Record<number, number>> = {};
    for (const slot of detailed.masteries) {
      m[slot.slot_index] = slot.mastery_id ?? "";
      d[slot.slot_index] = slot.invested_mastery_points;
      a[slot.slot_index] = {};
      p[slot.slot_index] = {};
      for (const ab of slot.actives) a[slot.slot_index][ab.index] = ab.invested_points;
      for (const pa of slot.passives) p[slot.slot_index][pa.index] = pa.invested_points;
    }
    setSlotMasteries(m);
    setSlotDivinity(d);
    setActiveRanks(a);
    setPassiveRanks(p);
  }, [detailed]);

  if (!detailed) {
    return <div className="card empty-state">Loading mastery &amp; skill tree data…</div>;
  }

  let dirty = false;
  for (const slot of detailed.masteries) {
    if ((slotMasteries[slot.slot_index] ?? "") !== (slot.mastery_id ?? "")) dirty = true;
    if ((slotDivinity[slot.slot_index] ?? 0) !== slot.invested_mastery_points) dirty = true;
    for (const ab of slot.actives) {
      if ((activeRanks[slot.slot_index]?.[ab.index] ?? ab.invested_points) !== ab.invested_points) {
        dirty = true;
      }
    }
    for (const pa of slot.passives) {
      if ((passiveRanks[slot.slot_index]?.[pa.index] ?? pa.invested_points) !== pa.invested_points) {
        dirty = true;
      }
    }
  }

  const buildRequest = (fullRefund: boolean): RespecRequest => {
    const mastery_edits: MasteryRespecDraft[] = detailed.masteries.map((slot) => {
      const targetMastery = slotMasteries[slot.slot_index] ?? "";
      const origMastery = slot.mastery_id ?? "";
      const switched = targetMastery !== origMastery;

      const changedActives: Record<number, number> = {};
      for (const ab of slot.actives) {
        const nextVal = activeRanks[slot.slot_index]?.[ab.index] ?? ab.invested_points;
        if (nextVal !== ab.invested_points) changedActives[ab.index] = nextVal;
      }

      const changedPassives: Record<number, number> = {};
      for (const pa of slot.passives) {
        const nextVal = passiveRanks[slot.slot_index]?.[pa.index] ?? pa.invested_points;
        if (nextVal !== pa.invested_points) changedPassives[pa.index] = nextVal;
      }

      const nextDiv = slotDivinity[slot.slot_index] ?? slot.invested_mastery_points;

      return {
        slot_index: slot.slot_index,
        new_mastery_id: switched ? (targetMastery || "none") : null,
        invested_mastery_points:
          !switched && nextDiv !== slot.invested_mastery_points ? nextDiv : null,
        active_ranks: switched ? {} : changedActives,
        passive_ranks: switched ? {} : changedPassives,
        clear_modifiers: fullRefund,
      };
    });

    return {
      mastery_edits,
      unspent_active_points: null,
      unspent_passive_points: null,
      unspent_mastery_points: null,
      full_refund: fullRefund,
    };
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <section className="card">
        <div className="card-header">
          <div>
            <h2 className="card-title">Mastery &amp; Skill Respec Studio</h2>
            <div style={{ fontSize: 12, color: "var(--text-muted)", marginTop: 4 }}>
              Class Title: <strong style={{ color: "var(--gold-bright)" }}>{character.summary.mastery_title}</strong>
            </div>
          </div>
          <div className="hero-actions">
            <button
              type="button"
              className="danger"
              disabled={saving || gameRunning}
              onClick={() => void onApplyRespec(buildRequest(true))}
              title="Refund all invested active, passive, and mastery points back into unspent pools"
            >
              Full Skill Refund
            </button>
            <button
              type="button"
              className="primary"
              disabled={!dirty || saving || gameRunning}
              onClick={() => void onApplyRespec(buildRequest(false))}
            >
              {saving ? "Applying Respec…" : "Backup & Apply Respec"}
            </button>
          </div>
        </div>

        <div className="status-pills" style={{ marginTop: 0 }}>
          <span className="pill aegean">
            Unspent Active Points: {detailed.unspent_active_points}
          </span>
          <span className="pill aegean">
            Unspent Passive Points: {detailed.unspent_passive_points}
          </span>
          <span className="pill gold">
            Unspent Mastery Points: {detailed.unspent_mastery_points}
          </span>
          <span className={`pill ${detailed.is_upgrading_unlocked ? "ok" : ""}`}>
            Divinity Upgrades: {detailed.is_upgrading_unlocked ? "Unlocked" : "Locked"}
          </span>
        </div>
      </section>

      <div className="panel-grid">
        {detailed.masteries.map((slot) => {
          const selectedMastery = slotMasteries[slot.slot_index] ?? "";
          const isSwitched = selectedMastery !== (slot.mastery_id ?? "");
          const tab = activeSubTab[slot.slot_index] ?? "actives";
          const divVal = slotDivinity[slot.slot_index] ?? slot.invested_mastery_points;

          return (
            <section key={slot.slot_index} className="card">
              <div className="card-header">
                <h3 className="card-title">
                  Mastery Slot {slot.slot_index + 1}: {slot.display_name}
                </h3>
                <select
                  value={selectedMastery}
                  disabled={saving}
                  onChange={(e) =>
                    setSlotMasteries({
                      ...slotMasteries,
                      [slot.slot_index]: e.target.value,
                    })
                  }
                >
                  {MASTERY_OPTIONS.map((opt) => (
                    <option key={opt.id} value={opt.id}>
                      {opt.label}
                    </option>
                  ))}
                </select>
              </div>

              {isSwitched ? (
                <div className="banner warn" style={{ margin: "0 0 12px" }}>
                  <span>
                    Switching to <strong>{selectedMastery || "Empty"}</strong> refunds invested
                    points and updates the character&apos;s class title on apply.
                  </span>
                </div>
              ) : (
                <>
                  <div className="stat-editor-grid" style={{ marginBottom: 14 }}>
                    <div className="stat-label">
                      <strong>Divinity / Mastery Points</strong>
                      <span>Tears: {slot.tears}</span>
                    </div>
                    <div className="stepper">
                      <button
                        type="button"
                        disabled={saving || divVal <= 0}
                        onClick={() =>
                          setSlotDivinity({
                            ...slotDivinity,
                            [slot.slot_index]: Math.max(0, divVal - 1),
                          })
                        }
                      >
                        −
                      </button>
                      <input
                        type="number"
                        min={0}
                        value={divVal}
                        disabled={saving}
                        onChange={(e) => {
                          const n = Number.parseInt(e.target.value, 10);
                          setSlotDivinity({
                            ...slotDivinity,
                            [slot.slot_index]: Number.isNaN(n) ? 0 : Math.max(0, n),
                          });
                        }}
                      />
                      <button
                        type="button"
                        disabled={saving}
                        onClick={() =>
                          setSlotDivinity({
                            ...slotDivinity,
                            [slot.slot_index]: divVal + 1,
                          })
                        }
                      >
                        +
                      </button>
                    </div>
                  </div>

                  {slot.actives.length === 0 && slot.passives.length === 0 ? (
                    <div className="empty-state" style={{ padding: "18px 10px" }}>
                      No ability slots saved for this mastery yet.
                    </div>
                  ) : (
                    <>
                      <div className="sub-tabs">
                        <button
                          type="button"
                          className={`sub-tab ${tab === "actives" ? "active" : ""}`}
                          onClick={() =>
                            setActiveSubTab({ ...activeSubTab, [slot.slot_index]: "actives" })
                          }
                        >
                          Active Skills ({slot.actives.length})
                        </button>
                        <button
                          type="button"
                          className={`sub-tab ${tab === "passives" ? "active" : ""}`}
                          onClick={() =>
                            setActiveSubTab({ ...activeSubTab, [slot.slot_index]: "passives" })
                          }
                        >
                          Passive Skills ({slot.passives.length})
                        </button>
                      </div>

                      <div className="skill-list">
                        {(tab === "actives" ? slot.actives : slot.passives).map((ab) => {
                          const map = tab === "actives" ? activeRanks : passiveRanks;
                          const val = map[slot.slot_index]?.[ab.index] ?? ab.invested_points;
                          const setVal = (next: number) => {
                            if (tab === "actives") {
                              setActiveRanks({
                                ...activeRanks,
                                [slot.slot_index]: {
                                  ...(activeRanks[slot.slot_index] ?? {}),
                                  [ab.index]: next,
                                },
                              });
                            } else {
                              setPassiveRanks({
                                ...passiveRanks,
                                [slot.slot_index]: {
                                  ...(passiveRanks[slot.slot_index] ?? {}),
                                  [ab.index]: next,
                                },
                              });
                            }
                          };

                          return (
                            <div
                              key={`${tab}-${ab.index}`}
                              className={`skill-row ${val > 0 ? "invested" : ""}`}
                            >
                              <div className="skill-info">
                                <div className="skill-name">
                                  {ab.display_name}
                                  {ab.modifier_count > 0 && (
                                    <span className="pill aegean" style={{ marginLeft: 8 }}>
                                      {ab.modifier_count} mods
                                    </span>
                                  )}
                                </div>
                                {ab.description && (
                                  <div className="skill-desc">{ab.description}</div>
                                )}
                              </div>
                              <div className="stepper">
                                <button
                                  type="button"
                                  disabled={saving || val <= 0}
                                  onClick={() => setVal(Math.max(0, val - 1))}
                                >
                                  −
                                </button>
                                <input
                                  type="number"
                                  min={0}
                                  value={val}
                                  disabled={saving}
                                  onChange={(e) => {
                                    const n = Number.parseInt(e.target.value, 10);
                                    setVal(Number.isNaN(n) ? 0 : Math.max(0, n));
                                  }}
                                />
                                <button
                                  type="button"
                                  disabled={saving}
                                  onClick={() => setVal(val + 1)}
                                >
                                  +
                                </button>
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    </>
                  )}
                </>
              )}
            </section>
          );
        })}
      </div>
    </div>
  );
}
