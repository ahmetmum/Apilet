export interface Reference {
  name: string;
  from: number;
  to: number;
}

/** Metindeki `{{ad}}` başvuruları. Yalnızca gösterim içindir; çözümleme Rust'tadır. */
export function findReferences(text: string): Reference[] {
  return [...text.matchAll(/\{\{([^{}\n]+)\}\}/g)].flatMap((match) => {
    const name = match[1]?.trim() ?? "";
    return name === "" ? [] : [{ name, from: match.index, to: match.index + match[0].length }];
  });
}
