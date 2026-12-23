import { DIR, type Listing } from "./api";
import { fold } from "./format";

export type SortKey = "name" | "modified" | "size" | "owner" | "mode";

const names = new WeakMap<Listing, string[]>();

/** Names used for searching are prepared once, on the first search. */
function folded(data: Listing): string[] {
  let found = names.get(data);
  if (!found) names.set(data, (found = data.names.map(fold)));
  return found;
}

/**
 * Indexes in `data` of the rows to show. Rust sends rows sorted by name, folders first; other
 * columns are sorted stably on top of that, so ties keep the name order.
 */
export function arrange(data: Listing, query: string, key: SortKey, descending: boolean): Int32Array {
  const wanted = fold(query.trim());
  let rows: Int32Array;
  if (wanted) {
    const all = folded(data);
    const found: number[] = [];
    for (let i = 0; i < all.length; i++) if (all[i].includes(wanted)) found.push(i);
    rows = Int32Array.from(found);
  } else {
    rows = Int32Array.from({ length: data.names.length }, (_, i) => i);
  }
  if (key === "name" && !descending) return rows;

  const files = rows.findIndex((i) => data.kinds[i] !== DIR);
  const split = files < 0 ? rows.length : files;
  const dirs = rows.subarray(0, split);
  const rest = rows.subarray(split);
  if (key === "name") {
    dirs.reverse();
    rest.reverse();
    return rows;
  }
  const values =
    key === "size" ? data.sizes : key === "modified" ? data.modified : key === "mode" ? data.modes : ownerRanks(data);
  const sign = descending ? -1 : 1;
  const compare = (a: number, b: number) => sign * (values[a] - values[b]) || a - b;
  // Folder sizes are not shown, so sorting by size leaves folders where they are.
  if (key !== "size") dirs.sort(compare);
  rest.sort(compare);
  return rows;
}

function ownerRanks(data: Listing): number[] {
  const order = data.owners.map((_, i) => i).sort((a, b) => data.owners[a].localeCompare(data.owners[b], "tr"));
  const rank: number[] = [];
  order.forEach((id, at) => (rank[id] = at));
  return data.owner_ids.map((id) => rank[id]);
}
