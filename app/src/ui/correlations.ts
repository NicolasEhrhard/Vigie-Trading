/** The correlations of the Bilan, said in plain French above their grid. */

/** Under this, either way, two lines show no visible link. */
const LINK = 0.2;
const SHOWN = 3;

export interface CorrelationPhrase {
  text: string;
  pairs: string[];
}

interface Pair {
  names: string;
  value: number;
}

const strength = (value: number) => (value >= 0.7 ? "très liés" : value >= 0.4 ? "liés" : "un peu liés");

export function correlationPhrases(names: string[], values: (number | null)[][]): CorrelationPhrase[] {
  // Each pair once: the grid is symmetric and its diagonal says nothing.
  const pairs: Pair[] = names.flatMap((name, row) =>
    names.slice(row + 1).flatMap((other, offset) => {
      const value = values[row][row + 1 + offset];
      return value === null ? [] : [{ names: `${name} et ${other}`, value }];
    }),
  );
  if (!pairs.length) return [];
  pairs.sort((a, b) => b.value - a.value);

  const together = pairs.filter((pair) => pair.value >= LINK).slice(0, SHOWN);
  const opposite = pairs.filter((pair) => pair.value <= -LINK).reverse().slice(0, SHOWN);
  const loosest = pairs.reduce((best, pair) => (Math.abs(pair.value) < Math.abs(best.value) ? pair : best));

  const phrases: CorrelationPhrase[] = [
    together.length
      ? {
          text: "Montent et baissent le plus souvent ensemble :",
          pairs: together.map((pair) => `${pair.names} : ${strength(pair.value)}`),
        }
      : { text: "Aucune paire ne monte et baisse nettement ensemble.", pairs: [] },
  ];
  if (Math.abs(loosest.value) < LINK) {
    phrases.push({ text: `Le moins de lien : ${loosest.names}.`, pairs: [] });
  }
  phrases.push(
    opposite.length
      ? { text: "Vont souvent à contresens :", pairs: opposite.map((pair) => pair.names) }
      : { text: "Aucune paire ne va nettement à contresens.", pairs: [] },
  );
  return phrases;
}
