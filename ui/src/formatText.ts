export function formatSkillDescription(raw: string | null | undefined): string {
  if (!raw) return "";

  const normalized = raw
    .replace(/\\r\\n/g, "\n")
    .replace(/\\r/g, "")
    .replace(/\\n/g, "\n")
    .replace(/\r\n/g, "\n")
    .replace(/\r/g, "");

  const lines = normalized.split("\n");
  const kept: string[] = [];
  let skippingNextLevel = false;

  for (const line of lines) {
    const trimmed = line.trim();
    if (/^Level\s*\{NextLevel\}\s*:?$/i.test(trimmed)) {
      skippingNextLevel = true;
      continue;
    }
    if (skippingNextLevel) {
      if (trimmed === "") {
        skippingNextLevel = false;
      }
      continue;
    }
    if (/^Level\s*\{CurrentLevel\}\s*:?$/i.test(trimmed)) {
      continue;
    }

    const cleaned = trimmed
      .replace(/\{[^}]+\}\s*\|[a-zA-Z_]+\([^)]*\)\s*%/g, "(scales)%")
      .replace(/\{[^}]+\}\s*\|[a-zA-Z_]+\([^)]*\)/g, "(scales)")
      .replace(/\{[^}]+\}\s*%/g, "(scales)%")
      .replace(/\{[^}]+\}/g, "(scales)")
      .trim();

    if (cleaned === "" || /^(\(scales\)|[\s:+%\-.,])*$/i.test(cleaned)) {
      if (cleaned === "" && kept.length > 0 && kept[kept.length - 1] !== "") {
        kept.push("");
      }
      continue;
    }
    if (/^Level\s+\(scales\)\s*:?$/i.test(cleaned)) {
      continue;
    }

    kept.push(cleaned);
  }

  return kept
    .join("\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}
