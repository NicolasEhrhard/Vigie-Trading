/** A sorted copy: names in French order, and a missing figure last in both directions. */
export function sortBy<T>(list: T[], read: (item: T) => string | number | undefined, desc: boolean): T[] {
  const way = desc ? -1 : 1;
  return [...list].sort((a, b) => {
    const x = read(a);
    const y = read(b);
    if (x === undefined || y === undefined) return Number(x === undefined) - Number(y === undefined);
    return way * (typeof x === "string" ? x.localeCompare(String(y), "fr") : x - Number(y));
  });
}
