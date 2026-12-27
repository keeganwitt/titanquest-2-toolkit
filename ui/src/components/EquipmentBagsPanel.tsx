import { useState } from "react";
import type { CharacterDetail, CharacterListItem, ItemSummary } from "../types";

interface Props {
  character: CharacterDetail;
  allCharacters: CharacterListItem[];
  gameRunning: boolean;
  saving: boolean;
  onDeleteItem: (containerIndex: number, slot: number) => Promise<void>;
  onTransferItem: (
    sourceContainer: number,
    sourceSlot: number,
    destCharacterId: string,
    destContainer: number
  ) => Promise<void>;
}

function ItemCard({
  item,
  actions,
}: {
  item: ItemSummary;
  actions?: React.ReactNode;
}) {
  const rarityClass = `rarity-${item.rarity.toLowerCase()}`;
  return (
    <div className={`item-card ${rarityClass}`}>
      <div className="item-slot-tag">
        <span>{item.slot_label}</span>
        <span>
          {item.rarity}
          {item.quantity > 1 ? ` ×${item.quantity}` : ""}
        </span>
      </div>
      <div className="item-name">{item.display_name}</div>
      <div className="item-stats">
        {item.level !== null && <span>Req Lv {item.level}</span>}
        {item.base_armor !== null && <span>Armor {Math.round(item.base_armor)}</span>}
        {item.base_attack_damage !== null && (
          <span>Damage {Math.round(item.base_attack_damage)}</span>
        )}
        {item.attack_speed_factor !== null && (
          <span>Speed {item.attack_speed_factor.toFixed(2)}</span>
        )}
        {item.gold_value !== null && <span>{item.gold_value}g</span>}
        {item.affix_count > 0 && <span>{item.affix_count} affixes</span>}
      </div>
      <div className="item-asset">{item.asset_name}</div>
      {actions && <div className="item-actions">{actions}</div>}
    </div>
  );
}

export function EquipmentBagsPanel({
  character,
  allCharacters,
  gameRunning,
  saving,
  onDeleteItem,
  onTransferItem,
}: Props) {
  const [selectedBag, setSelectedBag] = useState<number>(0);
  const [transferTargetChar, setTransferTargetChar] = useState<string>(
    character.summary.id
  );
  const [transferTargetBag, setTransferTargetBag] = useState<number>(0);

  const currentBag =
    character.inventories.find((b) => b.index === selectedBag) ??
    character.inventories[0];

  const transferableBags = [
    { index: 0, label: "Main Backpack" },
    { index: 3, label: "Extended Storage" },
    { index: 4, label: "Relics & Charms Bag" },
  ];

  const canModifyBag = currentBag && currentBag.index !== 2;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <section className="card">
        <div className="card-header">
          <h2 className="card-title">Equipped Gear ({character.equipment.length})</h2>
        </div>
        {character.equipment.length === 0 ? (
          <div className="empty-state">No equipped gear found.</div>
        ) : (
          <div className="item-grid">
            {character.equipment.map((item) => (
              <ItemCard key={`eq-${item.slot}`} item={item} />
            ))}
          </div>
        )}
      </section>

      <section className="card">
        <div className="card-header">
          <h2 className="card-title">Character Inventories &amp; Transfers</h2>
          {currentBag && (
            <span className="pill aegean">
              {currentBag.items.length} / {currentBag.num_slots} slots occupied
            </span>
          )}
        </div>

        <div className="sub-tabs">
          {character.inventories.map((bag) => (
            <button
              key={bag.index}
              type="button"
              className={`sub-tab ${bag.index === currentBag?.index ? "active" : ""}`}
              onClick={() => setSelectedBag(bag.index)}
            >
              {bag.label} ({bag.items.length})
            </button>
          ))}
        </div>

        {canModifyBag && (
          <div className="transfer-bar">
            <span>Transfer destination:</span>
            <select
              value={transferTargetChar}
              onChange={(e) => setTransferTargetChar(e.target.value)}
            >
              {allCharacters.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name} (Lv {c.level})
                  {c.id === character.summary.id ? " [Current]" : ""}
                </option>
              ))}
            </select>
            <select
              value={transferTargetBag}
              onChange={(e) => setTransferTargetBag(Number(e.target.value))}
            >
              {transferableBags.map((b) => (
                <option key={b.index} value={b.index}>
                  {b.label}
                </option>
              ))}
            </select>
          </div>
        )}

        {!currentBag || currentBag.items.length === 0 ? (
          <div className="empty-state">This container is currently empty.</div>
        ) : (
          <div className="item-grid">
            {currentBag.items.map((item) => (
              <ItemCard
                key={`bag-${currentBag.index}-${item.slot}`}
                item={item}
                actions={
                  canModifyBag ? (
                    <>
                      <button
                        type="button"
                        className="secondary"
                        disabled={
                          saving ||
                          gameRunning ||
                          (transferTargetChar === character.summary.id &&
                            transferTargetBag === currentBag.index)
                        }
                        onClick={() =>
                          void onTransferItem(
                            currentBag.index,
                            item.slot,
                            transferTargetChar,
                            transferTargetBag
                          )
                        }
                      >
                        Transfer
                      </button>
                      <button
                        type="button"
                        className="danger"
                        disabled={saving || gameRunning}
                        onClick={() => void onDeleteItem(currentBag.index, item.slot)}
                      >
                        Remove
                      </button>
                    </>
                  ) : undefined
                }
              />
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
