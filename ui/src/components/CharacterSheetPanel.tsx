import { useEffect, useState } from "react";
import type { CharacterDetail, CharacterEdits } from "../types";

interface Props {
  character: CharacterDetail;
  gameRunning: boolean;
  saving: boolean;
  onApplyEdits: (edits: CharacterEdits) => Promise<void>;
}

interface DraftState {
  unspent_ap: number;
  might: number;
  knowledge: number;
  agility: number;
  vigor: number;
  gold: number;
  unspent_active_points: number;
  unspent_passive_points: number;
  unspent_mastery_points: number;
}

function fromCharacter(ch: CharacterDetail): DraftState {
  return {
    unspent_ap: ch.attributes.unspent_ap,
    might: ch.attributes.might,
    knowledge: ch.attributes.knowledge,
    agility: ch.attributes.agility,
    vigor: ch.attributes.vigor,
    gold: ch.gold,
    unspent_active_points: ch.masteries.unspent_active_points,
    unspent_passive_points: ch.masteries.unspent_passive_points,
    unspent_mastery_points: ch.masteries.unspent_mastery_points,
  };
}

function StatStepper({
  label,
  hint,
  value,
  step = 1,
  disabled,
  onChange,
}: {
  label: string;
  hint: string;
  value: number;
  step?: number;
  disabled: boolean;
  onChange: (next: number) => void;
}) {
  return (
    <>
      <div className="stat-label">
        <strong>{label}</strong>
        <span>{hint}</span>
      </div>
      <div className="stepper">
        <button
          type="button"
          disabled={disabled || value <= 0}
          onClick={() => onChange(Math.max(0, value - step))}
        >
          −
        </button>
        <input
          type="number"
          min={0}
          value={value}
          disabled={disabled}
          onChange={(e) => {
            const parsed = Number.parseInt(e.target.value, 10);
            onChange(Number.isNaN(parsed) ? 0 : Math.max(0, parsed));
          }}
        />
        <button
          type="button"
          disabled={disabled}
          onClick={() => onChange(value + step)}
        >
          +
        </button>
      </div>
    </>
  );
}

export function CharacterSheetPanel({
  character,
  gameRunning,
  saving,
  onApplyEdits,
}: Props) {
  const [draft, setDraft] = useState<DraftState>(() => fromCharacter(character));

  useEffect(() => {
    setDraft(fromCharacter(character));
  }, [character]);

  const base = fromCharacter(character);
  const dirty =
    draft.unspent_ap !== base.unspent_ap ||
    draft.might !== base.might ||
    draft.knowledge !== base.knowledge ||
    draft.agility !== base.agility ||
    draft.vigor !== base.vigor ||
    draft.gold !== base.gold ||
    draft.unspent_active_points !== base.unspent_active_points ||
    draft.unspent_passive_points !== base.unspent_passive_points ||
    draft.unspent_mastery_points !== base.unspent_mastery_points;

  const totalInvested = draft.might + draft.knowledge + draft.agility + draft.vigor;

  const handleApply = async () => {
    const edits: CharacterEdits = {
      unspent_ap: draft.unspent_ap !== base.unspent_ap ? draft.unspent_ap : null,
      might: draft.might !== base.might ? draft.might : null,
      knowledge: draft.knowledge !== base.knowledge ? draft.knowledge : null,
      agility: draft.agility !== base.agility ? draft.agility : null,
      vigor: draft.vigor !== base.vigor ? draft.vigor : null,
      gold: draft.gold !== base.gold ? draft.gold : null,
      unspent_active_points:
        draft.unspent_active_points !== base.unspent_active_points
          ? draft.unspent_active_points
          : null,
      unspent_passive_points:
        draft.unspent_passive_points !== base.unspent_passive_points
          ? draft.unspent_passive_points
          : null,
      unspent_mastery_points:
        draft.unspent_mastery_points !== base.unspent_mastery_points
          ? draft.unspent_mastery_points
          : null,
    };
    await onApplyEdits(edits);
  };

  return (
    <div className="panel-grid">
      <section className="card">
        <div className="card-header">
          <h2 className="card-title">Attributes &amp; Resources</h2>
          <span className="pill gold">Invested AP: {totalInvested}</span>
        </div>

        <div className="stat-editor-grid">
          <StatStepper
            label="Unspent Attribute Points"
            hint="Available points to spend on attributes"
            value={draft.unspent_ap}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, unspent_ap: v })}
          />
          <StatStepper
            label="Might"
            hint="Physical damage & heavy armor"
            value={draft.might}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, might: v })}
          />
          <StatStepper
            label="Knowledge"
            hint="Elemental/spell power & energy"
            value={draft.knowledge}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, knowledge: v })}
          />
          <StatStepper
            label="Agility"
            hint="Pierce/bleed, attack speed & dodge"
            value={draft.agility}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, agility: v })}
          />
          <StatStepper
            label="Vigor"
            hint="Maximum health & survivability"
            value={draft.vigor}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, vigor: v })}
          />
          <StatStepper
            label="Gold"
            hint="Carried gold coins"
            value={draft.gold}
            step={100}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, gold: v })}
          />
        </div>

        <div className="card-header" style={{ marginTop: 18 }}>
          <h3 className="card-title">Unspent Mastery Pools</h3>
        </div>

        <div className="stat-editor-grid">
          <StatStepper
            label="Active Skill Points"
            hint="Available points for active skills & modifiers"
            value={draft.unspent_active_points}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, unspent_active_points: v })}
          />
          <StatStepper
            label="Passive Skill Points"
            hint="Available points for passive skills"
            value={draft.unspent_passive_points}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, unspent_passive_points: v })}
          />
          <StatStepper
            label="Mastery Tier Points"
            hint="Available points for mastery divinity tiers"
            value={draft.unspent_mastery_points}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, unspent_mastery_points: v })}
          />
        </div>

        <div className="apply-bar">
          <button
            type="button"
            disabled={!dirty || saving}
            onClick={() => setDraft(base)}
          >
            Reset Draft
          </button>
          <button
            type="button"
            className="primary"
            disabled={!dirty || saving || gameRunning}
            onClick={handleApply}
          >
            {saving ? "Backing up & Saving…" : "Backup & Apply Changes"}
          </button>
        </div>
      </section>

      <section className="card">
        <div className="card-header">
          <h2 className="card-title">Chronicle &amp; World Progress</h2>
          <span className="pill aegean">{character.summary.difficulty}</span>
        </div>

        <div className="kv-list">
          <span className="kv-label">Monsters Slain</span>
          <span className="kv-val">{character.meta_stats.kill_counter.toLocaleString()}</span>

          <span className="kv-label">Strongest Foe Slain</span>
          <span className="kv-val">
            {character.meta_stats.strongest_kill_name
              ? `${character.meta_stats.strongest_kill_name} (Lv ${character.meta_stats.strongest_kill_level ?? "?"})`
              : "None recorded"}
          </span>

          <span className="kv-label">Last Town Hub</span>
          <span className="kv-val">{character.last_town_hub ?? "Unknown"}</span>

          <span className="kv-label">World Map Asset</span>
          <span className="kv-val">{character.level_map_name ?? "Unknown"}</span>

          <span className="kv-label">Active Quest Buckets</span>
          <span className="kv-val">{character.active_quest_buckets}</span>

          <span className="kv-label">Save Version</span>
          <span className="kv-val">
            {character.summary.project_version ?? `UE ${character.summary.engine_version}`}
          </span>
        </div>

        <div className="card-header" style={{ marginTop: 18 }}>
          <h3 className="card-title">
            Discovered Waypoints ({character.waypoints.length})
          </h3>
        </div>
        <div className="tag-cloud">
          {character.waypoints.length === 0 ? (
            <span className="kv-label">No waypoints discovered yet.</span>
          ) : (
            character.waypoints.map((wp) => (
              <span key={wp} className="tag-chip">
                {wp}
              </span>
            ))
          )}
        </div>

        <div className="card-header" style={{ marginTop: 18 }}>
          <h3 className="card-title">
            Obtained Rewards ({character.obtained_rewards.length})
          </h3>
        </div>
        <div className="tag-cloud">
          {character.obtained_rewards.length === 0 ? (
            <span className="kv-label">None recorded.</span>
          ) : (
            character.obtained_rewards.map((rw) => (
              <span key={rw} className="tag-chip">
                {rw}
              </span>
            ))
          )}
        </div>
      </section>
    </div>
  );
}
