// Les onglets de la maquette, posés autour de la vraie page de Vigie.
import { emit } from "@tauri-apps/api/event";
import { NOW, COURTIERS as M, courant, chiffres, lignes, parIsin, levier, installer } from "./coeur.js";
import { montant, montantSigne, sensPerso, nombre, estDiscret, onDiscret } from "../src/format";

const Vraie = Date, decalage = NOW * 1000 - Vraie.now();
globalThis.Date = class extends Vraie { constructor(...a) { if (a.length) super(...a); else super(Vraie.now() + decalage); } static now() { return Vraie.now() + decalage; } };
try { localStorage.setItem("ui.theme", "dark"); } catch { /* fichier local */ }
installer();

const $ = (s) => document.querySelector(s), tous = (s) => [...document.querySelectorAll(s)];
const el = (html) => { const t = document.createElement("template"); t.innerHTML = html.trim(); return t.content.firstChild; };

/* ---- La page de l'app, réorganisée en deux rangées ---- */
const app = $("#app"), barre = $(".barre"), cadre = el('<div class="cadre"></div>'), bande = el('<div class="barre bande"></div>');
document.body.prepend(cadre); cadre.append(bande, barre); barre.classList.add("tete-c");
const nomApp = $(".nom-app"); nomApp.firstChild.replaceWith(el("<span>Vigie</span>")); nomApp.insertBefore($("#majIcone"), $("#versionApp"));
const zone = el('<nav class="les-onglets" aria-label="Mes courtiers"></nav>'), reste = el('<button type="button" class="reste" data-act="reste" hidden></button>'), ajout = el('<button type="button" class="ajouter-c" data-act="ajout" title="Connecter un courtier" aria-label="Connecter un courtier">+</button>');
bande.append(nomApp, zone, reste, ajout, $(".recherche"), $("#cloche"), $("#reglagesApp"));
const type = el('<span class="type-c"></span>'); barre.prepend(type);
const extra = [el('<div class="total" id="lvLevier" hidden></div>'), el('<div class="total" id="lvMarge" hidden></div>')]; barre.querySelector("#total").parentElement.before(...extra);
const bandeau = el('<div class="bandeau-c" hidden></div>'); cadre.append(bandeau);
const compte = el('<section class="compte-l" hidden></section>'); $("#compte").after(compte);
const pageM = el('<section id="vueMaquette" hidden></section>'); $(".page-vue").append(pageM);
new ResizeObserver(() => { document.documentElement.style.setProperty("--haut", cadre.offsetHeight + "px"); ajuster(); }).observe(cadre);

/* ---- Les mots qui changent avec le courtier ; construire.mjs les branche dans la copie de l'app ---- */
window.__m = {
  groupe: (t) => (levier() ? { "Dans mon PEA": "Spread betting", "Dans mon CTO": "CFD" }[t] : undefined),
  compte: (k) => (levier() ? { PEA: "Spread betting", CTO: "CFD" }[k] : undefined),
  prix: (isin, p) => (levier() ? nombre(p) : undefined),
  badge: (isin) => { const t = parIsin[isin]; return levier() && t?.q ? `${t.q > 0 ? "Achat" : "Vente"} · ${estDiscret() ? "••••" : Math.abs(t.q)} € par point` : undefined; },
  quantite: (p) => { const t = parIsin[p.isin]; return levier() && t ? `${t.q > 0 ? "Achat" : "Vente"} · ${estDiscret() ? "••••" : Math.abs(t.q)} €/pt` : undefined; },
  pru: () => (levier() ? "Ouverture" : undefined),
  source: (place) => (levier() ? "Graphique et gains : cours IG." : M[courant.id].fichier ? `Graphique et gains : cours ${place}, différés.` : `Graphique : cours ${place}. Gains : prix ${M[courant.id].nom}.`),
  isin: (t) => (levier() ? parIsin[t.isin]?.place : undefined),
  niveaux: (isin) => { const t = parIsin[isin]; return levier() && t?.stop ? [{ prix: t.stop, nom: "Stop", couleur: "--baisse" }, { prix: t.limite, nom: "Limite", couleur: "--hausse" }] : []; },
};

/* ---- Les pages propres à un type ---- */
const g = (x) => `<span class="num ${sensPerso(x)}">${montantSigne(x, 0)}</span>`, e0 = (x) => montant(x, 0);
const trio = (l) => `<section class="trio-m">${l.map(([t, v]) => `<div><span>${t}</span><b class="num">${v}</b></div>`).join("")}</section>`;
const tableau = (h, l) => `<table><thead><tr>${h.map((x) => `<th>${x}</th>`).join("")}</tr></thead><tbody>${l.map((r) => `<tr>${r.map((x) => `<td class="num">${x}</td>`).join("")}</tr>`).join("")}</tbody></table>`;
const parMois = (v) => `<div class="mois-m">${v.map((x, i) => `<div><span class="num">${e0(x)}</span><i style="height:${(x / Math.max(...v)) * 112}px"></i>${["juil.", "août", "sept.", "oct.", "nov.", "déc."][i]}</div>`).join("")}</div>`;
const PROPRES = {
  Marge() { const c = chiffres(); return trio([["Capital", e0(c.total)], ["Marge utilisée", `${e0(c.marge)} (${nombre(c.part, 0)} %)`], ["Disponible", e0(c.dispo)]]) + `<section><h2>Si tous tes marchés vont contre toi</h2>${tableau(["Mouvement", "Perte", "Capital restant"], [1, 2, 5].map((x) => [`${x} %`, g((-c.expo * x) / 100), e0(c.total - (c.expo * x) / 100)]))}<p class="note">Calcul simple sur l'exposition, sans tenir compte des stops.</p></section><section><h2>Exposition par marché</h2><div class="expo-m">${lignes().map((t) => { const v = Math.abs(t.q) * t.cours; return `<span>${t.nom}</span><i style="width:${(v / c.expo) * 100}%"></i><span class="num">${e0(v)}</span>`; }).join("")}</div></section>`; },
  "Frais de nuit"() { const v = [31, 44, 38, 52, 47, 36]; return trio([["Ce mois-ci", e0(36)], ["Sur 6 mois", e0(248)], ["Moyenne par mois", e0(248 / 6)]]) + `<section><h2>Par mois</h2>${parMois(v)}</section><section><h2>Ce mois-ci, par marché</h2>${tableau(["Marché", "Nuits", "Frais"], [["France 40", 15, e0(21)], ["Allemagne 40", 15, e0(9)], ["EUR/USD", 11, e0(6)]])}<p class="note">Le courtier prélève ces frais chaque nuit où une position reste ouverte.</p></section>`; },
  Historique() { const l = [["France 40", "Achat", "8 010", "8 092", "2 jours", 164], ["Or", "Achat", "4 105", "4 081", "5 heures", -48], ["EUR/USD", "Vente", "11 830", "11 764", "4 jours", 66], ["Allemagne 40", "Achat", "24 180", "24 065", "1 jour", -115], ["Pétrole Brent", "Vente", "6 640", "6 512", "6 jours", 128]]; return trio([["Résultat de décembre", g(195)], ["Gagnantes", "3 sur 5"], ["Frais de nuit du mois", e0(36)]]) + `<section><h2>Positions fermées en décembre</h2>${tableau(["Marché", "Sens", "Ouverture", "Clôture", "Durée", "Résultat"], l.map((x) => [...x.slice(0, 5), g(x[5])]))}<p class="note">Vigie ne calcule pas encore l'impôt sur les comptes à levier.</p></section>`; },
  Récompenses() { return trio([["Ce mois-ci", e0(12)], ["Sur 6 mois", e0(69)], ["Jetons concernés", "2"]]) + `<section><h2>Par mois</h2>${parMois([9, 11, 10, 13, 14, 12])}</section><section><h2>Ce mois-ci, par jeton</h2>${tableau(["Jeton", "Reçu", "Valeur"], [["Ethereum", "0,0022", e0(7)], ["Solana", "0,034", e0(5)]])}</section>`; },
};
const TYPES = {
  comptant: { nom: "Comptant", phrase: "Tu possèdes les titres." },
  levier: { nom: "Levier", phrase: "CFD et spread betting, avec une marge.", pages: [["Positions", "marches"], ["Marge"], ["Frais de nuit"], ["Historique"], ["Actualités", "actualites"]] },
  crypto: { nom: "Crypto", phrase: "Tu possèdes les jetons.", pages: [["Marchés", "marches"], ["Bilan", "bilan"], ["Récompenses"], ["Fiscalité", "fiscalite"], ["Actualités", "actualites"]] },
};

/* ---- L'état ---- */
const etat = { sit: "normal", liste: ["tr", "xtb", "ig"], st: {}, page: {}, isin: {} };
let ouvert = null; // la page propre affichée, ou null pour une page de l'app
let navM = null;
const st = (id) => etat.st[id] || "ok";
const logo = (id) => { const c = parseInt(M[id].coul.slice(1), 16), clair = ((c >> 16) * 299 + ((c >> 8) & 255) * 587 + (c & 255) * 114) / 1000 > 150; return `<span class="logo-courtier" style="background:${M[id].coul};color:${clair ? "#1b1f27" : "#f4f6f9"}" aria-hidden="true">${M[id].sigle}</span>`; };
const ligne2 = (id) => { const s = { code: ["attend", "Code demandé"], deco: ["eteint", "Déconnecté"], vieux: ["attend", "Fichier ancien"] }[st(id)]; if (s) return `<small class="${s[0]}">${s[1]}</small>`; const j = chiffres(id).jour; return `<small class="num ${sensPerso(j)}">${montantSigne(j)}</small>`; };
const info = (id) => ({ code: "Code demandé", deco: "Déconnecté, données du 18 déc.", vieux: "Fichier du 4 nov. 2026" })[st(id)] || (M[id].fichier ? "Fichier du 19 déc. 2026" : "À jour, lu à l'instant");

function onglets() {
  zone.innerHTML = etat.liste.map((id) => { const a = id === courant.id; return `<div class="onglet-c ${a ? "actif" : ""} ${st(id)}" data-onglet="${id}" draggable="true"><button type="button" class="aller" data-mod="${id}" ${a ? 'aria-current="true"' : ""} title="${M[id].nom} · ${info(id)}">${logo(id)}<span><b>${M[id].nom}</b>${ligne2(id)}</span></button>${a ? `<button type="button" class="plus" data-act="menu" data-id="${id}" aria-label="Actions pour ${M[id].nom}">⋯</button>` : ""}</div>`; }).join("");
  ajout.hidden = false; ajuster();
}
let caches = [];
function ajuster() {
  const deborde = () => zone.scrollWidth > zone.clientWidth + 1, t = [...zone.children]; if (!t.length) { reste.hidden = true; return; }
  zone.classList.remove("serre"); t.forEach((x) => (x.style.display = "")); reste.hidden = true; caches = [];
  if (deborde()) zone.classList.add("serre");
  if (deborde()) { reste.hidden = false; reste.textContent = "+9 ▾"; for (const x of t.slice().reverse()) { if (!deborde()) break; if (!x.classList.contains("actif")) { x.style.display = "none"; caches.unshift(x.dataset.onglet); } } reste.textContent = `+${caches.length} ▾`; }
}
function entete() {
  const id = courant.id, m = M[id], t = m.types[0], c = chiffres(), lev = t === "levier";
  document.documentElement.style.setProperty("--m", m.coul); type.textContent = TYPES[t].nom;
  extra.forEach((x) => (x.hidden = !lev)); compte.hidden = !lev;
  extra[0].innerHTML = lev ? `<div class="num">× ${nombre(c.levier, 2)}</div><small>levier</small>` : ""; extra[1].innerHTML = lev ? `<div class="num">${nombre(c.part, 0)} %</div><small>marge utilisée</small>` : "";
  if (lev) compte.innerHTML = `<ul><li><span>Capital</span><span class="num">${e0(c.total)}</span></li><li><span>Gains en cours</span>${g(c.gain)}</li><li><span>Marge utilisée</span><span class="num">${e0(c.marge)}</span></li></ul><div class="jauge"><i style="width:${c.part}%"></i></div><ul><li><span>Disponible</span><span class="num">${e0(c.dispo)}</span></li><li><span>Exposition</span><span class="num">${e0(c.expo)}</span></li></ul><p class="discret">L'exposition n'est pas ton argent.</p>`;
  // Un filtre par compte qui existe, pas plus.
  const a = { PEA: lev || m.comptes.includes("PEA"), CTO: lev || m.comptes.includes("CTO"), Crypto: m.comptes.includes("Crypto") }, mots = lev ? { PEA: "Spread", CTO: "CFD" } : {};
  tous("#filtreListe button, #compte button, #bilanCompte button").forEach((b) => { const k = b.dataset.f ?? { CRYPTO: "Crypto" }[b.dataset.c] ?? b.dataset.c; if (k in a) { b.style.display = a[k] ? "" : "none"; b.textContent = mots[k] ?? k; } });
  $(".liste h2").firstChild.textContent = lev ? "Mes positions" : "Mes titres"; $('#triPositions [data-tri="titre"]').textContent = lev ? "Marché" : "Titre"; $('#triPositions [data-tri="valeur"]').textContent = lev ? "Exposition" : "Valeur";
  tous('.centre [data-action="fiche"], .centre [data-action="simuler"]').forEach((b) => (b.style.display = lev ? "none" : "")); $("#palette .pied").textContent = `Seuls les ${lev ? "marchés" : "titres"} disponibles chez ${m.nom} apparaissent. Entrée pour ouvrir, Ctrl Entrée pour suivre, Échap pour fermer.`;
  const s = st(id), b = (cl, texte, bouton, act) => { bandeau.hidden = false; bandeau.innerHTML = `<i class="${cl}"></i><span>${texte}</span><button type="button" class="bascule ${cl ? "fort" : ""}" data-act="${act}" data-id="${id}">${bouton}</button>`; };
  if (s === "code") b("attente", `<strong>${m.nom} demande un code.</strong> En attendant, tu vois les derniers cours de clôture.`, "Saisir le code", "code");
  else if (s === "deco") b("gris", `<strong>${m.nom} est déconnecté.</strong> Tu vois tes données du 18 déc. 2026.`, "Se connecter", "ok");
  else if (s === "vieux") b("attente", `<strong>Ton fichier ${m.nom} date du 4 nov. 2026.</strong> Si tu as acheté ou vendu depuis, importe la suite.`, "Importer la suite", "ok");
  else if (m.fichier) b("", `<strong>Opérations jusqu'au 19 déc. 2026</strong>, lues dans ton fichier ${m.nom}`, "Importer la suite", "ok");
  else bandeau.hidden = true;
}

/* ---- La navigation ---- */
const native = $(".vues");
function fermerPropre() { if (!ouvert) return; ouvert = null; pageM.hidden = true; app.classList.remove("vue-page"); $(".page-vue").querySelectorAll(":scope > section").forEach((s) => (s.hidden = true)); }
function marquer() { const v = window.__vigie?.state.view; navM?.querySelectorAll("button").forEach((b) => { if (ouvert ? b.dataset.page === ouvert : b.dataset.vue === v) b.setAttribute("aria-current", "page"); else b.removeAttribute("aria-current"); }); }
function aller(nom, vue) {
  fermerPropre();
  window.__vigie.vue(vue ?? "marches");
  if (!vue) { ouvert = nom; app.classList.add("vue-page"); $(".page-vue").querySelectorAll(":scope > section").forEach((s) => (s.hidden = true)); pageM.hidden = false; pageM.innerHTML = `<div class="page-m">${PROPRES[nom]()}</div>`; $(".page-vue").scrollTop = 0; }
  marquer();
}
function navigation() {
  navM?.remove(); navM = null; const p = TYPES[M[courant.id].types[0]].pages; native.style.display = p ? "none" : ""; if (!p) return;
  navM = el(`<nav class="vues" aria-label="Pages de ${M[courant.id].nom}">${p.map(([n, v]) => `<button type="button" data-page="${n}" ${v ? `data-vue="${v}"` : ""}>${n}</button>`).join("")}</nav>`); native.after(navM);
  navM.addEventListener("click", (ev) => { const b = ev.target.closest("button"); if (b) aller(b.dataset.page, b.dataset.vue); });
}
new MutationObserver(marquer).observe(native, { subtree: true, attributes: true, attributeFilter: ["aria-current"] });

async function ouvrir(id) {
  const v = window.__vigie; fermerMenus();
  if (courant.id && !courant.vide) { etat.isin[courant.id] = v.state.isin; etat.page[courant.id] = ouvert ? { nom: ouvert } : { vue: v.state.view === "fiche" ? "marches" : v.state.view }; }
  fermerPropre();
  document.body.classList.toggle("sans-courtier", !id); courant.vide = !id;
  if (!id) { zone.innerHTML = ""; reste.hidden = true; ajout.hidden = true; bandeau.hidden = true; courant.id = "tr"; v.vue("marches"); await emit("connections-changed"); return; }
  courant.id = id; courant.deconnecte = ["code", "deco"].includes(st(id));
  onglets(); entete(); navigation();
  await emit("connections-changed");
  await v.changer(etat.isin[id] ?? lignes(id)[0].isin);
  const p = etat.page[id] ?? { vue: "marches" }, permis = TYPES[M[id].types[0]].pages;
  if (p.nom) aller(p.nom); else aller(null, !permis || permis.some((x) => x[1] === p.vue) ? p.vue : "marches");
}

/* ---- Les menus et les dialogues ---- */
let menu = null; const voile = el('<div class="voile-courtiers" hidden><div class="dialogue-courtiers" role="dialog" aria-modal="true"></div></div>'); document.body.append(voile);
function fermerMenus() { menu?.remove(); menu = null; voile.hidden = true; }
function poser(html, ancre) { const deja = menu?.dataset.cle === html; fermerMenus(); if (deja) return; menu = el(`<div class="menu-c">${html}</div>`); menu.dataset.cle = html; cadre.append(menu); menu.style.left = Math.max(8, Math.min(ancre.getBoundingClientRect().left, innerWidth - 280)) + "px"; }
function menuOnglet(id) {
  const m = M[id], i = etat.liste.indexOf(id), b = (act, t, non, cl = "") => `<button type="button" class="${cl}" data-act="${act}" data-id="${id}" ${non ? "disabled" : ""}>${t}</button>`;
  poser(`<p class="info">${m.comptes.join(", ")}<br>${info(id)}</p>${st(id) === "code" ? b("code", "Saisir le code") : st(id) === "deco" ? b("ok", "Se connecter") : b("ok", m.fichier ? "Importer la suite" : "Synchroniser maintenant")}<hr>${b("gauche", "Déplacer l'onglet à gauche", !i)}${b("droite", "Déplacer l'onglet à droite", i === etat.liste.length - 1)}${st(id) === "deco" ? "" : "<hr>" + b("confirme", `${m.fichier ? "Retirer" : "Déconnecter"} ${m.nom}…`, false, "rouge")}`, $(`[data-onglet="${id}"]`));
}
function dialogue(titre, html) { fermerMenus(); voile.firstChild.innerHTML = `<header><h2>${titre}</h2><button type="button" class="fermer" data-act="fermer" aria-label="Fermer">×</button></header><div class="corps">${html}</div>`; voile.hidden = false; voile.querySelector("input")?.focus(); }
function choisir() {
  dialogue("Connecter un courtier", `<p>Chaque courtier a son onglet : rien ne se mélange. Vigie ne fait que lire, jamais d'ordre.</p>${Object.entries(TYPES).map(([k, t]) => `<h3>${t.nom} <span class="discret" style="font-weight:400">${t.phrase}</span></h3><div class="choix">${Object.keys(M).filter((id) => M[id].types[0] === k).map((id) => { const la = etat.liste.includes(id); return `<button type="button" class="carte-choix" data-ajouter="${id}" ${la ? "disabled" : ""}>${logo(id)}<span class="titre">${M[id].nom}</span><span class="etiquette">${la ? "Déjà connecté" : M[id].exemple ? "Exemple" : M[id].fichier ? "Import de relevé" : "Connexion"}</span></button>`; }).join("")}</div>`).join("")}`);
}
function agir(act, id, b) {
  const l = etat.liste, i = l.indexOf(id);
  if (act === "menu") return menuOnglet(id);
  if (act === "reste") return poser(caches.map((x) => `<button type="button" data-mod="${x}">${logo(x)}<span>${M[x].nom}</span>${ligne2(x)}</button>`).join(""), b);
  if (act === "confirme") { const m = M[id]; return poser(`<p class="info">${m.fichier ? `Vigie efface les comptes et opérations importés de ${m.nom}. Ton fichier n'est pas touché : tu pourras le réimporter.` : `Vigie oublie tes identifiants de ${m.nom}, mais garde tes données. L'onglet reste là, sans mise à jour.`}</p><div class="actions-dialogue"><button type="button" class="secondaire petit" data-act="fermer">Annuler</button><button type="button" class="danger" data-act="oter" data-id="${id}">${m.fichier ? "Retirer" : "Déconnecter"}</button></div>`, $(`[data-onglet="${id}"]`)); }
  if (act === "ajout") return choisir();
  if (act === "code") return dialogue(`Code de ${M[id].nom}`, `<p>Saisis le code à 4 chiffres reçu sur ton téléphone.</p><input class="code" inputmode="numeric" maxlength="4" autocomplete="off" aria-label="Code à 4 chiffres"><div class="actions-dialogue"><button type="button" class="secondaire" data-act="fermer">Annuler</button><button type="button" class="principal" data-act="ok" data-id="${id}">Valider</button></div>`);
  fermerMenus();
  if (act === "gauche" || act === "droite") { const j = i + (act === "gauche" ? -1 : 1); [l[i], l[j]] = [l[j], l[i]]; onglets(); }
  if (act === "ok") { delete etat.st[id]; void ouvrir(id); }
  if (act === "oter") { if (!M[id].fichier) { etat.st[id] = "deco"; void ouvrir(id); } else { l.splice(i, 1); void ouvrir(l[Math.max(0, i - 1)] ?? null); } }
}
const SITS = { normal: ["Tous les jours", ["tr", "xtb", "ig"], {}], agir: ["Un courtier attend", ["tr", "xtb", "ig"], { tr: "code", xtb: "vieux", ig: "deco" }], huit: ["8 courtiers", ["tr", "xtb", "ig", "bb", "ib", "kr", "dg", "et"], {}], vide: ["Premier lancement", [], {}] };
const regie = el(`<div class="regie-m" role="toolbar" aria-label="Commandes de la maquette"><span>Maquette</span>${Object.entries(SITS).map(([k, s]) => `<button type="button" data-sit="${k}" aria-pressed="${k === "normal"}">${s[0]}</button>`).join("")}<span>M pour cacher</span></div>`); document.body.append(regie);
function situation(k) { etat.sit = k; etat.liste = [...SITS[k][1]]; etat.st = { ...SITS[k][2] }; etat.page = {}; regie.querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.sit === k))); void ouvrir(etat.liste[0] ?? null); }

document.addEventListener("click", (ev) => {
  const b = ev.target.closest("[data-act], [data-mod], [data-ajouter], [data-sit]"), d = b?.dataset;
  if (!b) { if (ev.target === voile || (menu && !menu.contains(ev.target))) fermerMenus(); return; }
  if (d.act) agir(d.act, d.id, b); else if (d.sit) situation(d.sit);
  else if (d.mod) { if (d.mod === courant.id) fermerMenus(); else void ouvrir(d.mod); }
  else if (d.ajouter) { etat.liste.push(d.ajouter); void ouvrir(d.ajouter); }
});
document.addEventListener("contextmenu", (ev) => { const o = ev.target.closest("[data-onglet]"); if (o) { ev.preventDefault(); menuOnglet(o.dataset.onglet); } });
document.addEventListener("keydown", (ev) => { if (ev.key === "Escape") fermerMenus(); if (ev.key.toLowerCase() === "m" && !ev.ctrlKey && !ev.target.closest?.("input, textarea, select")) regie.hidden = !regie.hidden; });
document.addEventListener("click", (ev) => { if (document.body.classList.contains("sans-courtier") && ev.target.closest(".vide-courtier button, .etat-vide button")) { ev.stopPropagation(); choisir(); } }, true);
let traine = null; const sur = (ev) => ev.target.closest?.("[data-onglet]"), net = () => tous(".cible").forEach((x) => x.classList.remove("cible"));
document.addEventListener("dragstart", (ev) => { traine = sur(ev)?.dataset.onglet ?? null; });
document.addEventListener("dragover", (ev) => { const o = sur(ev); net(); if (traine && o) { ev.preventDefault(); o.classList.add("cible"); } });
document.addEventListener("drop", (ev) => { const o = sur(ev); if (!traine || !o) return; ev.preventDefault(); const c = o.dataset.onglet; if (c !== traine) { etat.liste = etat.liste.filter((x) => x !== traine); etat.liste.splice(etat.liste.indexOf(c), 0, traine); } traine = null; onglets(); });
document.addEventListener("dragend", () => { traine = null; net(); });

onglets(); entete();
await import("../src/main.ts");
await import("./coquille.css");
while (!window.__vigie) await new Promise((r) => setTimeout(r, 20));
onDiscret(() => { onglets(); entete(); if (ouvert) pageM.innerHTML = `<div class="page-m">${PROPRES[ouvert]()}</div>`; });
navigation();
await window.__vigie.changer(lignes()[0].isin); // les petites courbes de la liste, sans attendre la minute suivante
document.documentElement.dataset.pret = "1";
