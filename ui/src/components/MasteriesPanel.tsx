import { useEffect, useState } from "react";
import type {
  CharacterDetail,
  DetailedMasteryState,
  MasteryRespecDraft,
  RespecRequest,
} from "../types";
import { SkillTreeCanvas, type TreeSkillNode } from "./SkillTreeCanvas";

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
              Class Title:{" "}
              <strong style={{ color: "var(--gold-bright)" }}>
                {character.summary.mastery_title}
              </strong>
            </div>
          </div>
          <div className="hero-actions">
            <button
              type="button"
              className="danger"
              disabled={saving || gameRunning}
              onClick={() => void onApplyRespec(buildRequest(true))}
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

      {detailed.masteries.map((slot) => {
        const selectedMastery = slotMasteries[slot.slot_index] ?? "";
        const isSwitched = selectedMastery !== (slot.mastery_id ?? "");
        const divVal = slotDivinity[slot.slot_index] ?? slot.invested_mastery_points;

        const activeNodes: TreeSkillNode[] = slot.actives.map((ab) => ({
          id: `a-${ab.index}`,
          skillKey: ab.skill_key,
          name: ab.display_name,
          description: ab.description,
          rank: activeRanks[slot.slot_index]?.[ab.index] ?? ab.invested_points,
          isPassive: false,
          modifierCount: ab.modifier_count,
        }));

        const passiveNodes: TreeSkillNode[] = slot.passives.map((pa) => ({
          id: `p-${pa.index}`,
          skillKey: pa.skill_key,
          name: pa.display_name,
          description: pa.description,
          rank: passiveRanks[slot.slot_index]?.[pa.index] ?? pa.invested_points,
          isPassive: true,
          modifierCount: pa.modifier_count,
        }));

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
              <div className="banner warn" style={{ margin: 0 }}>
                <span>
                  Switching to <strong>{selectedMastery || "Empty"}</strong> refunds invested
                  points and updates the character&apos;s class title on apply.
                </span>
              </div>
            ) : slot.mastery_id ? (
              <SkillTreeCanvas
                masteryId={slot.mastery_id}
                masteryName={slot.display_name}
                divinity={divVal}
                actives={activeNodes}
                passives={passiveNodes}
                disabled={saving}
                onChangeDivinity={(next) =>
                  setSlotDivinity({ ...slotDivinity, [slot.slot_index]: next })
                }
                onChangeSkillRank={(node, nextRank) => {
                  const idx = Number(node.id.slice(2));
                  if (node.isPassive) {
                    setPassiveRanks({
                      ...passiveRanks,
                      [slot.slot_index]: {
                        ...(passiveRanks[slot.slot_index] ?? {}),
                        [idx]: nextRank,
                      },
                    });
                  } else {
                    setActiveRanks({
                      ...activeRanks,
                      [slot.slot_index]: {
                        ...(activeRanks[slot.slot_index] ?? {}),
                        [idx]: nextRank,
                      },
                    });
                  }
                }}
              />
            ) : (
              <div className="empty-state" style={{ padding: "18px 10px" }}>
                No mastery chosen in Slot {slot.slot_index + 1} yet. Pick one from the dropdown above to assign it.
              </div>
            )}
          </section>
        );
      })}
    </div>
  );
}
