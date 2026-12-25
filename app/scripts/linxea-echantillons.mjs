// Fabrique les échantillons de `docs/linxea-samples/` : la forme de l'export Excel de Linxea (docs/linxea.md),
// avec un contrat, des parts et des montants INVENTÉS. Lancer : node scripts/linxea-echantillons.mjs
import { mkdirSync, writeFileSync } from 'node:fs';
import { X, zip } from './zip.mjs';

const DOSSIER = new URL('../docs/linxea-samples/', import.meta.url);
const NS = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main';
const REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
const PAQUET = 'http://schemas.openxmlformats.org/package/2006';
const lettre = (i) => String.fromCharCode(65 + i);

/** Comme Linxea : préfixe `x:`, textes dans les cellules, aucun texte partagé, `dimension` faux. */
function classeur(nom, lignes) {
  const cellule = (v, ref) => typeof v === 'number'
    ? `<x:c r="${ref}" s="2"><x:v>${v}</x:v></x:c>`
    : `<x:c r="${ref}" t="str">${v === '' ? '<x:v />' : `<x:v>${X(v)}</x:v>`}</x:c>`;
  const type = 'application/vnd.openxmlformats-officedocument.spreadsheetml.';
  const tete = '<?xml version="1.0" encoding="utf-8"?>';
  return zip([
    ['xl/workbook.xml', `${tete}<x:workbook xmlns:x="${NS}"><x:sheets><x:sheet name="${X(nom)}" sheetId="1" r:id="R1" xmlns:r="${REL}" /></x:sheets></x:workbook>`],
    ['xl/styles.xml', `${tete}<x:styleSheet xmlns:x="${NS}"><x:fonts><x:font /><x:font><x:b /></x:font></x:fonts><x:fills><x:fill /></x:fills><x:borders><x:border /></x:borders><x:cellXfs><x:xf /><x:xf fontId="1" /><x:xf numFmtId="4" applyNumberFormat="1" /></x:cellXfs></x:styleSheet>`],
    ['xl/worksheets/sheet1.xml', `${tete}<x:worksheet xmlns:x="${NS}"><x:dimension ref="A1" /><x:sheetData>${lignes.map((l, i) => `<x:row r="${i + 1}">${l.map((v, c) => cellule(v, lettre(c) + (i + 1))).join('')}</x:row>`).join('')}</x:sheetData></x:worksheet>`],
    ['_rels/.rels', `${tete}<Relationships xmlns="${PAQUET}/relationships"><Relationship Type="${REL}/officeDocument" Target="/xl/workbook.xml" Id="R0" /></Relationships>`],
    ['xl/_rels/workbook.xml.rels', `${tete}<Relationships xmlns="${PAQUET}/relationships"><Relationship Type="${REL}/worksheet" Target="/xl/worksheets/sheet1.xml" Id="R1" /><Relationship Type="${REL}/styles" Target="/xl/styles.xml" Id="R2" /></Relationships>`],
    ['[Content_Types].xml', `${tete}<Types xmlns="${PAQUET}/content-types"><Default Extension="xml" ContentType="${type}sheet.main+xml" /><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml" /><Override PartName="/xl/worksheets/sheet1.xml" ContentType="${type}worksheet+xml" /><Override PartName="/xl/styles.xml" ContentType="${type}styles+xml" /></Types>`],
  ]);
}

const FEUILLE = 'Tous les comptes';
const ENTETES = ['Placement', 'N° Contrat', 'Titulaire 1', 'Titulaire 2', 'Produit', 'Catégorie', 'Sous-catégorie', 'Nom du support', 'ISIN', 'Nbre de parts', 'Dernière cotation', 'Date', 'Somme en Compte', 'Plus ou Moins Value', 'Prix de Revient Moyen',
  'Perf.% Deb. année', 'Perf.% 1 sem.', 'Perf.% 1 mois', 'Perf.% 6 mois', 'Perf.% 3 ans', 'Perf.% 5 ans', 'Perf.% 10 ans'];
const COL = Object.fromEntries(ENTETES.map((t, i) => [t, i]));
const r2 = (x) => Math.round(x * 100) / 100;

const MONDE = ['Fonds Actions', 'Actions Internationales', 'iShares Core MSCI World', 'IE00B4L5Y983'];
const CARMIGNAC = ['Fonds Actions', 'Actions Internationales', 'Carmignac Investissement', 'FR0010148981'];
const PIERRE = ['Immobilier', 'SCPI', 'SCPI Exemple Pierre', ''];
const EUROS = ['Fonds en euros', '', 'Fonds Euro Exemple', ''];

/** Une ligne de l'export : les montants suivent des parts, de la cotation et du prix de revient. */
function ligne([categorie, sous, nom, isin], parts, cote, date, pru, contrat = '10000002', produit = 'Linxea Spirit 2') {
  return ['Assurance vie', contrat, 'TITULAIRE INVENTÉ', '', produit, categorie, sous, nom, isin,
    parts.toFixed(6), cote, date, r2(parts * cote), r2(parts * (cote - pru)), pru, '', '1,250000 %', '-0,500000 %', '', '', '', ''];
}
/** Un fonds en euros sans parts : forme SUPPOSÉE, jamais vue dans un vrai export. */
const sansParts = ([categorie, sous, nom, isin], somme) =>
  ['Assurance vie', '10000002', 'TITULAIRE INVENTÉ', '', 'Linxea Spirit 2', categorie, sous, nom, isin, '', '', '', somme, '', '', '', '', '', '', '', '', ''];

const COMPLET = [
  ligne(MONDE, 62.41837, 109.85, '18/12/2026', 96.2),
  ligne(CARMIGNAC, 1.2431, 2994.1, '17/12/2026', 2612.4),
  ligne(PIERRE, 24.50216, 198, '30/09/2026', 201.1),
  sansParts(EUROS, 6214.3),
];
/** `lignes` avec une cellule changée. */
const change = (lignes, rang, colonne, valeur) => lignes.map((l, i) => (i === rang ? l.map((v, c) => (c === COL[colonne] ? valeur : v)) : l));
const export_ = (lignes, entetes = ENTETES) => classeur(FEUILLE, [entetes, ...lignes]);

mkdirSync(DOSSIER, { recursive: true });
const ecrire = (nom, octets) => writeFileSync(new URL(nom, DOSSIER), octets);
ecrire('un-support.xlsx', export_([ligne(MONDE, 62.41837, 109.85, '18/12/2026', 96.2)]));
ecrire('complet.xlsx', export_(COMPLET));
// Trois mois plus tôt : moins de parts, pas encore de Carmignac.
ecrire('avant.xlsx', export_([
  ligne(MONDE, 55.1, 104.3, '18/09/2026', 95.1),
  ligne(PIERRE, 24.55, 198, '30/06/2026', 201.1),
  sansParts(EUROS, 6010.1),
]));
// Le même jour que `complet.xlsx`, avec d'autres parts.
ecrire('meme-jour.xlsx', export_([ligne(MONDE, 70, 109.85, '18/12/2026', 97), ...COMPLET.slice(1)]));
ecrire('deux-lignes.xlsx', export_([ligne(MONDE, 40, 109.85, '18/12/2026', 96.2), ligne(MONDE, 22.41837, 109.85, '18/12/2026', 99)]));
ecrire('deux-contrats.xlsx', export_([...COMPLET, ligne(MONDE, 10, 109.85, '16/12/2026', 100, '20000003', 'Linxea Exemple')]));
// Les colonnes dans l'ordre inverse : elles se cherchent par leur nom.
const inverse = (l) => [...l].reverse();
ecrire('autre-ordre.xlsx', export_(COMPLET.map(inverse), inverse(ENTETES)));
ecrire('colonne-absente.xlsx', export_(COMPLET, ENTETES.map((t) => (t === 'ISIN' ? 'Code' : t))));
ecrire('montant-faux.xlsx', export_(change(COMPLET, 1, 'Somme en Compte', 3999.99)));
ecrire('parts-illisibles.xlsx', export_(change(COMPLET, 0, 'Nbre de parts', 'soixante')));
ecrire('date-illisible.xlsx', export_(change(COMPLET, 0, 'Date', '18 décembre')));
ecrire('sans-date.xlsx', export_([sansParts(EUROS, 6214.3)]));
ecrire('vide.xlsx', export_([]));
ecrire('etranger.xlsx', classeur('Feuil1', [['Date', 'Libellé'], ['01/01/2026', 'Un autre tableau']]));
