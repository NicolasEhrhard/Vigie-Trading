// Fabrique les échantillons de `docs/linxea-samples/` : la forme du « Relevé de Situation » PDF de
// Linxea (docs/linxea.md), avec un contrat, des parts et des montants INVENTÉS. Lancer :
// node scripts/linxea-echantillons.mjs
import { mkdirSync, writeFileSync } from 'node:fs';
import { deflateSync } from 'node:zlib';

const DOSSIER = new URL('../docs/linxea-samples/', import.meta.url);

/** Les octets WinAnsi d'un texte, échappés pour une chaîne de PDF. */
const chaine = (texte) => [...texte].map((c) => {
  const code = c === '€' ? 0x80 : c === '’' ? 0x92 : c.charCodeAt(0);
  if (code > 255) throw new Error(`hors de WinAnsi : ${c}`);
  if (c === '(' || c === ')' || c === '\\') return `\\${c}`;
  return code < 127 && code >= 32 ? c : `\\${code.toString(8).padStart(3, '0')}`;
}).join('');

/** `pages` : pour chacune, des lignes `[y depuis le haut, [x, texte], ...]`. */
function pdf(pages) {
  const objets = [];
  const ajoute = (corps) => objets.push(corps);
  ajoute('<< /Type /Catalog /Pages 2 0 R >>');
  ajoute(null); // les pages, une fois connues
  ajoute('<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman /Encoding /WinAnsiEncoding >>');
  const enfants = [];
  for (const lignes of pages) {
    const contenu = lignes.flatMap(([y, ...cellules]) => cellules.map(([x, texte]) =>
      `BT 1 0 0 1 ${x} ${(842 - y).toFixed(1)} Tm /F1 8 Tf (${chaine(texte)}) Tj ET`)).join('\n');
    const comprime = deflateSync(Buffer.from(contenu, 'latin1'));
    ajoute(Buffer.concat([Buffer.from(`<< /Length ${comprime.length} /Filter /FlateDecode >>\nstream\n`), comprime, Buffer.from('\nendstream')]));
    ajoute(`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents ${objets.length} 0 R >>`);
    enfants.push(`${objets.length} 0 R`);
  }
  objets[1] = `<< /Type /Pages /Kids [${enfants.join(' ')}] /Count ${enfants.length} >>`;
  const morceaux = [Buffer.from('%PDF-1.4\n')];
  const places = [];
  let taille = morceaux[0].length;
  objets.forEach((corps, i) => {
    places.push(taille);
    const objet = Buffer.concat([Buffer.from(`${i + 1} 0 obj\n`), Buffer.from(corps), Buffer.from('\nendobj\n')]);
    morceaux.push(objet);
    taille += objet.length;
  });
  const table = places.map((p) => `${String(p).padStart(10, '0')} 00000 n \n`).join('');
  morceaux.push(Buffer.from(`xref\n0 ${objets.length + 1}\n0000000000 65535 f \n${table}trailer\n<< /Size ${objets.length + 1} /Root 1 0 R >>\nstartxref\n${taille}\n%%EOF\n`));
  return Buffer.concat(morceaux);
}

const fr = (x, d = 2) => x.toLocaleString('fr-FR', { minimumFractionDigits: d, maximumFractionDigits: d }).replace(/\u202f/g, ' ');
const eur = (x) => `${fr(x)} €`;

const MONDE = 'iShares Core MSCI World (IE00B4L5Y983)';
const EMERGENTS = 'iShares Core MSCI EM IMI (IE00BKM4GZ66)';
const EUROS = 'Fonds Euro Exemple';
/** Un mouvement : support, montant net, valeur de part et parts (absentes d'un fonds en euros). */
const m = (support, montant, part, parts) => ({ support, montant, part, parts });
const op = (nom, jour, brut, ...mouvements) => ({ nom, jour, brut, mouvements });

const OPERATIONS = [
  op('Versement initial', '03/03/2026', 1000, m(EUROS, 1000)),
  op('Arbitrage de fin de délai de renonciation', '02/04/2026', 1000, m(EUROS, -1000), m(MONDE, 600, 96, 6.25), m(EMERGENTS, 400, 32, 12.5)),
  op('Arbitrage ponctuel', '14/05/2026', 390, m(EMERGENTS, -390, 31.2, -12.5), m(MONDE, 390, 97.5, 4)),
  op('Versement libre programmé', '15/06/2026', 200, m(MONDE, 200, 100, 2)),
  op('Frais de gestion sur UC', '18/06/2026', -1.55, m(MONDE, -1.55, 101.2, -0.01531)),
  op('Versement libre programmé', '15/09/2026', 200, m(MONDE, 200, 104, 1.92308)),
  op('Frais de gestion sur UC', '17/09/2026', -1.85, m(MONDE, -1.85, 104.5, -0.0177)),
  op('Frais de gestion sur UC', '16/12/2026', -1.92, m(MONDE, -1.92, 108.4, -0.01768)),
];

const PIED = [
  [728, [39.5, 'Page 1 / 1']],
  [749.5, [33, "Ce document n'a pas de valeur contractuelle."]],
];
const entete = (numero) => [
  [155, [332, 'MADAME PERSONNE INVENTÉE']],
  [195.8, [33, 'Votre contrat LINXEA Spirit 2']],
  [207.3, [33, `Votre numéro de contrat : ${numero}`]],
  [218.8, [33, "Date d'effet : 3 mars 2026"]],
  [251.3, [33, 'PARIS, le 24 décembre 2026']],
  [274.1, [33, 'Objet : Relevé de Situation']],
];

/** La situation : `{ nom, part, jour, parts, valeur, pru }` ; sans `part`, un fonds en euros. */
function premiere(numero, arrete, supports, total) {
  const lignes = [...entete(numero), [406, [213, `SITUATION AU ${arrete}`]], [440, [30, 'Gestion libre']], [459, [124, 'Support'], [535.5, '%']]];
  let y = 481;
  for (const s of supports) {
    const [nom, code] = s.nom.includes(' (') ? [s.nom.slice(0, s.nom.lastIndexOf(' (')), s.nom.slice(s.nom.lastIndexOf(' (') + 1)] : [s.nom, ''];
    const chiffres = s.part === undefined
      ? [[482, eur(s.valeur)], [544, '100 %']]
      : [[292, eur(s.part)], [322, s.jour], [400, fr(s.parts, 5)], [482, eur(s.valeur)], [544, '100 %']];
    // Un nom long tient sur deux lignes, autour de celle des chiffres, comme dans le vrai.
    if (code) lignes.push([y - 4.6, [30, nom]], [y, ...chiffres], [y + 4.6, [30, code]]);
    else lignes.push([y, [30, nom], ...chiffres]);
    y += 20;
  }
  lignes.push([y, [30, `Montant de la valeur atteinte au ${arrete}`], [475, eur(total)]]);
  return [...lignes, ...PIED];
}

function revient(supports) {
  const lignes = [[83, [238, 'Contrat n° inventé']], [117, [176, 'PRIX DE REVIENT MOYEN AU 24 DÉCEMBRE 2026']], [174, [139, 'Support']]];
  let y = 196;
  for (const s of supports.filter((x) => x.pru)) {
    lignes.push([y, [30, s.nom], [350, eur(s.pru)], [446, eur(s.parts * (s.part - s.pru))], [542, '2,48 %']]);
    y += 13;
  }
  lignes.push([y + 4, [33, '* Le PRM représente le prix d’achat moyen d’un support, frais de gestion déduits.']]);
  lignes.push([303, [38, 'Valeur de rachat*'], [522, eur(supports.reduce((t, s) => t + s.valeur, 0))]]);
  return lignes;
}

/** Les opérations, sur autant de pages qu'il faut : une opération peut passer d'une page à l'autre. */
function detail(pages, operations) {
  let lignes = pages[pages.length - 1];
  lignes.push([379, [233, 'DÉTAIL DES OPÉRATIONS']], [391, [33, "Liste des opérations réalisées depuis l'origine de votre contrat."]]);
  let y = 421;
  const place = (haut, ...cellules) => {
    if (y + haut > 700) {
      lignes.push(...PIED);
      lignes = [[83, [238, 'Contrat n° inventé']]];
      pages.push(lignes);
      y = 114;
    }
    lignes.push([y, ...cellules]);
    y += haut;
  };
  for (const o of operations) {
    place(17, [33, o.nom], [250, `Date de valeur : ${o.jour}`], [480, `Montant brut : ${eur(o.brut)}`]);
    place(18, [30, 'Gestion libre']);
    place(18, [139, 'Support'], [282, 'Montant net en euros'], [449, 'Nombre de parts']);
    for (const x of o.mouvements) {
      place(13, [30, x.support], [329, eur(x.montant)],
        ...(x.part === undefined ? [] : [[412, eur(x.part)], [486, fr(x.parts, 5)]]), [524, o.jour]);
    }
    y += 19;
  }
  lignes.push(...PIED);
  lignes = [[83, [238, 'Contrat n° inventé']], [125, [53, "Toujours attentifs au suivi de votre dossier, nous restons à votre disposition."]]];
  pages.push(lignes);
}

function releve({ numero = '10000002', arrete = '24 DÉCEMBRE 2026', supports, total, operations }) {
  const pages = [premiere(numero, arrete, supports, total ?? supports.reduce((t, s) => t + s.valeur, 0)), revient(supports)];
  detail(pages, operations);
  return pdf(pages);
}

const monde = (parts, part, jour, pru) => ({ nom: MONDE, parts, part, jour, valeur: Math.round(parts * part * 100) / 100, pru });
const COMPLET = { supports: [monde(14.12239, 110.8, '24/12/2026', 98.07)], operations: OPERATIONS };
const change = (rang, patch) => OPERATIONS.map((o, i) => (i === rang ? { ...o, ...patch } : o));

mkdirSync(DOSSIER, { recursive: true });
const ecrire = (nom, octets) => writeFileSync(new URL(nom, DOSSIER), octets);

ecrire('releve.pdf', releve(COMPLET));
ecrire('avant.pdf', releve({ arrete: '15 SEPTEMBRE 2026', supports: [monde(14.15777, 104, '15/09/2026', 97.9)], operations: OPERATIONS.slice(0, 6) }));
// Un fonds en euros sans parts, avec ses intérêts : forme SUPPOSÉE, jamais vue dans un vrai relevé.
ecrire('autre-contrat.pdf', releve({ numero: '20000003', supports: [{ nom: EUROS, valeur: 512.3 }], operations: [op('Versement initial', '05/05/2026', 500, m(EUROS, 500))] }));
ecrire('rachat.pdf', releve({ ...COMPLET, operations: [...OPERATIONS, op('Rachat partiel', '18/12/2026', -100, m(MONDE, -100, 109.9, -0.90992))] }));
ecrire('parts-fausses.pdf', releve({ ...COMPLET, supports: [monde(15, 110.8, '24/12/2026', 98.07)] }));
ecrire('montant-faux.pdf', releve({ ...COMPLET, operations: change(3, { mouvements: [m(MONDE, 250, 100, 2)] }) }));
ecrire('arbitrage-faux.pdf', releve({ ...COMPLET, operations: change(2, { mouvements: [m(MONDE, 390, 97.5, 4)] }) }));
ecrire('total-faux.pdf', releve({ ...COMPLET, total: 2000 }));
ecrire('sans-operation.pdf', releve({ ...COMPLET, operations: [] }));
ecrire('etranger.pdf', pdf([[[100, [30, 'Une facture inventée']], [120, [30, 'Total'], [400, '12,00 €']]]]));
console.log('Échantillons écrits dans docs/linxea-samples/');
