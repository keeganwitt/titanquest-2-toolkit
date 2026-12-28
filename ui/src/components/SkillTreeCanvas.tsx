import { useEffect, useMemo, useState } from "react";
import { getCachedMasteryIconBundle, getMasteryIconBundle } from "../api";
import { formatSkillDescription } from "../formatText";
import type { CodexModifierEntry, MasteryIconBundle } from "../types";

export interface TreeSkillNode {
  id: string;
  skillKey: string;
  name: string;
  description: string | null;
  rank: number;
  isPassive: boolean;
  modifiers?: CodexModifierEntry[];
  selectedModifiers?: string[];
  modifierCount?: number;
}

interface Props {
  masteryId: string;
  masteryName: string;
  slogan?: string;
  divinity: number;
  maxDivinity?: number;
  actives: TreeSkillNode[];
  passives: TreeSkillNode[];
  disabled?: boolean;
  onChangeDivinity: (next: number) => void;
  onChangeSkillRank: (node: TreeSkillNode, nextRank: number) => void;
  onToggleModifier?: (node: TreeSkillNode, modKey: string) => void;
}

const TIER_THRESHOLDS = [0, 6, 12, 18];

export function SkillTreeCanvas({
  masteryId,
  masteryName,
  slogan,
  divinity,
  maxDivinity = 24,
  actives,
  passives,
  disabled = false,
  onChangeDivinity,
  onChangeSkillRank,
  onToggleModifier,
}: Props) {
  const [bundle, setBundle] = useState<MasteryIconBundle | null>(() =>
    masteryId ? getCachedMasteryIconBundle(masteryId) : null
  );
  const [treeKind, setTreeKind] = useState<"actives" | "passives">("actives");
  const [selectedId, setSelectedId] = useState<string | null>(null);

  const activeKeys = useMemo(() => actives.map((s) => s.skillKey), [actives]);
  const passiveKeys = useMemo(() => passives.map((s) => s.skillKey), [passives]);

  useEffect(() => {
    if (!masteryId) {
      setBundle(null);
      return;
    }
    const cached = getCachedMasteryIconBundle(masteryId);
    if (cached) {
      setBundle(cached);
    }
    let cancelled = false;
    void getMasteryIconBundle(masteryId, activeKeys, passiveKeys)
      .then((b) => {
        if (!cancelled) setBundle(b);
      })
      .catch(() => {
        if (!cancelled) setBundle(null);
      });
    return () => {
      cancelled = true;
    };
  }, [masteryId, activeKeys, passiveKeys]);

  const nodes = treeKind === "actives" ? actives : passives;

  // Distribute skills evenly across the 4 Divinity tier columns (matching TQ2's 4-tier mastery layout).
  const tiers = useMemo(() => {
    const buckets: TreeSkillNode[][] = [[], [], [], []];
    if (nodes.length === 0) return buckets;
    const perCol = Math.max(1, Math.ceil(nodes.length / 4));
    nodes.forEach((node, idx) => {
      const col = Math.min(3, Math.floor(idx / perCol));
      buckets[col].push(node);
    });
    return buckets;
  }, [nodes]);

  const selectedNode =
    nodes.find((n) => n.id === selectedId) ?? nodes[0] ?? null;

  const divPct = Math.min(100, Math.max(0, (divinity / maxDivinity) * 100));

  return (
    <div className="tq2-tree-wrap">
      <div className="tq2-tree-header">
        <div className="tq2-tree-emblem-row">
          {bundle?.emblem_url ? (
            <img
              src={bundle.emblem_url}
              alt={masteryName}
              className="tq2-mastery-emblem"
            />
          ) : (
            <div className="tq2-mastery-emblem placeholder">
              {masteryName.slice(0, 2).toUpperCase()}
            </div>
          )}
          <div>
            <div className="tq2-tree-title">{masteryName}</div>
            {slogan && <div className="tq2-tree-slogan">{slogan}</div>}
          </div>
        </div>

        <div className="sub-tabs" style={{ marginBottom: 0 }}>
          <button
            type="button"
            className={`sub-tab ${treeKind === "actives" ? "active" : ""}`}
            onClick={() => {
              setTreeKind("actives");
              setSelectedId(null);
            }}
          >
            Active Tree ({actives.length})
          </button>
          <button
            type="button"
            className={`sub-tab ${treeKind === "passives" ? "active" : ""}`}
            onClick={() => {
              setTreeKind("passives");
              setSelectedId(null);
            }}
          >
            Passive Tree ({passives.length})
          </button>
        </div>
      </div>

      <div className="tq2-tree-canvas">
        {/* SVG backdrop connecting Divinity tiers horizontally and branching up into tier columns */}
        <svg className="tq2-tree-svg" viewBox="0 0 800 320" preserveAspectRatio="none">
          <line
            x1="80"
            y1="290"
            x2="720"
            y2="290"
            stroke="rgba(223, 175, 84, 0.32)"
            strokeWidth="3"
          />
          {TIER_THRESHOLDS.map((req, colIdx) => {
            const cx = 100 + colIdx * 200;
            const unlocked = divinity >= req;
            return (
              <g key={req}>
                <line
                  x1={cx}
                  y1="290"
                  x2={cx}
                  y2="28"
                  stroke={
                    unlocked
                      ? "rgba(223, 175, 84, 0.45)"
                      : "rgba(152, 167, 188, 0.16)"
                  }
                  strokeWidth={unlocked ? "2" : "1.5"}
                  strokeDasharray={unlocked ? undefined : "5 5"}
                />
                <circle
                  cx={cx}
                  cy="290"
                  r="6"
                  fill={unlocked ? "#dfaf54" : "#243551"}
                  stroke="#f4cf80"
                  strokeWidth="1.5"
                />
              </g>
            );
          })}
        </svg>

        <div className="tq2-tier-columns">
          {tiers.map((colNodes, colIdx) => {
            const reqDiv = TIER_THRESHOLDS[colIdx];
            const unlocked = divinity >= reqDiv;
            return (
              <div
                key={colIdx}
                className={`tq2-tier-col ${unlocked ? "unlocked" : "locked"}`}
              >
                <div className="tq2-tier-label">
                  Tier {colIdx + 1} · Div {reqDiv}
                </div>
                <div className="tq2-tier-nodes">
                  {colNodes.map((node) => {
                    const iconUrl = bundle?.skill_icons[node.skillKey];
                    const isSelected = selectedNode?.id === node.id;
                    const invested = node.rank > 0;
                    return (
                      <button
                        key={node.id}
                        type="button"
                        className={`tq2-skill-node ${node.isPassive ? "passive" : "active"} ${
                          invested ? "invested" : ""
                        } ${isSelected ? "selected" : ""}`}
                        title={`${node.name} (Left-click: select/+1, Right-click: -1)`}
                        onClick={() => {
                          if (isSelected && !disabled) {
                            onChangeSkillRank(node, node.rank + 1);
                          } else {
                            setSelectedId(node.id);
                          }
                        }}
                        onContextMenu={(e) => {
                          e.preventDefault();
                          if (!disabled && node.rank > 0) {
                            onChangeSkillRank(node, node.rank - 1);
                          }
                        }}
                      >
                        <div className="tq2-skill-icon-box">
                          {iconUrl ? (
                            <img src={iconUrl} alt={node.name} className="tq2-skill-icon" />
                          ) : (
                            <span className="tq2-skill-fallback">
                              {node.name.slice(0, 2).toUpperCase()}
                            </span>
                          )}
                          <span className="tq2-skill-rank-badge">{node.rank}</span>
                        </div>
                        <span className="tq2-skill-node-name">{node.name}</span>
                      </button>
                    );
                  })}
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {/* Interactive Divinity Bar */}
      <div className="tq2-divinity-bar-row">
        <span className="tq2-divinity-label">Divinity</span>
        <button
          type="button"
          disabled={disabled || divinity <= 0}
          onClick={() => onChangeDivinity(Math.max(0, divinity - 1))}
        >
          −
        </button>
        <div className="tq2-divinity-track">
          <div className="tq2-divinity-fill" style={{ width: `${divPct}%` }} />
          <span className="tq2-divinity-text">
            {divinity} / {maxDivinity}
          </span>
        </div>
        <button
          type="button"
          disabled={disabled || divinity >= maxDivinity}
          onClick={() => onChangeDivinity(Math.min(maxDivinity, divinity + 1))}
        >
          +
        </button>
      </div>

      {/* Selected Skill Inspector & Modifier/Feat Connections */}
      {selectedNode && (
        <div className="tq2-skill-inspector">
          <div className="tq2-inspector-head">
            <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
              {bundle?.skill_icons[selectedNode.skillKey] && (
                <img
                  src={bundle.skill_icons[selectedNode.skillKey]}
                  alt={selectedNode.name}
                  className="tq2-inspector-icon"
                />
              )}
              <div>
                <div className="skill-name">{selectedNode.name}</div>
                <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                  {selectedNode.isPassive ? "Passive Skill" : "Active Skill"} · Rank{" "}
                  <strong style={{ color: "var(--gold-bright)" }}>{selectedNode.rank}</strong>
                </div>
              </div>
            </div>

            <div className="stepper">
              <button
                type="button"
                disabled={disabled || selectedNode.rank <= 0}
                onClick={() =>
                  onChangeSkillRank(selectedNode, Math.max(0, selectedNode.rank - 1))
                }
              >
                −
              </button>
              <input
                type="number"
                min={0}
                value={selectedNode.rank}
                disabled={disabled}
                onChange={(e) => {
                  const n = Number.parseInt(e.target.value, 10);
                  onChangeSkillRank(selectedNode, Number.isNaN(n) ? 0 : Math.max(0, n));
                }}
              />
              <button
                type="button"
                disabled={disabled}
                onClick={() => onChangeSkillRank(selectedNode, selectedNode.rank + 1)}
              >
                +
              </button>
            </div>
          </div>

          {selectedNode.description && (
            <div className="skill-desc" style={{ marginTop: 8 }}>
              {formatSkillDescription(selectedNode.description)}
            </div>
          )}

          {selectedNode.modifiers && selectedNode.modifiers.length > 0 && (
            <div style={{ marginTop: 10 }}>
              <div className="kv-label" style={{ fontSize: 11, marginBottom: 6 }}>
                Connected {selectedNode.isPassive ? "Feats" : "Modifiers"} (click to toggle)
              </div>
              <div className="tag-cloud" style={{ marginTop: 0 }}>
                {selectedNode.modifiers.map((mod) => {
                  const active = selectedNode.selectedModifiers?.includes(mod.key) ?? false;
                  return (
                    <button
                      key={mod.key}
                      type="button"
                      className={`mod-chip ${active ? "active" : ""}`}
                      title={formatSkillDescription(mod.description)}
                      disabled={disabled || !onToggleModifier}
                      onClick={() => onToggleModifier?.(selectedNode, mod.key)}
                    >
                      {active ? "✓ " : ""}
                      {mod.name}
                    </button>
                  );
                })}
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
