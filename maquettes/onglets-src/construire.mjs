// Construit maquettes/onglets.html : la vraie page de Vigie (dernier commit), un cœur simulé et les onglets autour.
//   node construire.mjs <dossier temporaire>
import { execSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const ici = dirname(fileURLToPath(import.meta.url)), depot = resolve(ici, "../.."), tmp = resolve(process.argv[2]), app = join(tmp, "app");
mkdirSync(tmp, { recursive: true });
for (const d of ["src", "maquette", "dist"]) rmSync(join(app, d), { recursive: true, force: true });
execSync(`git archive --format=tar -o "${join(tmp, "app.tar")}" HEAD app/src app/index.html`, { cwd: depot });
execSync("tar -xf app.tar", { cwd: tmp });
if (!existsSync(join(app, "node_modules"))) symlinkSync(join(depot, "app/node_modules"), join(app, "node_modules"), "junction");
mkdirSync(join(app, "maquette"));
for (const f of ["coeur.js", "coquille.js", "coquille.css"]) cpSync(join(ici, f), join(app, "maquette", f));

// Les quelques mots qui dépendent du courtier. Une ligne introuvable arrête tout.
function retoucher(fichier, paires) { const p = join(app, fichier); let s = readFileSync(p, "utf8").replaceAll("\r\n", "\n"); for (const [a, b] of paires) { if (s.split(a).length !== 2) throw Error(`${fichier} : ${a}`); s = s.replace(a, () => b); } writeFileSync(p, s); }
const m = "(window as any).__m?";
retoucher("src/ui/watchlist.ts", [['element("li", "groupe", title)', `element("li", "groupe", ${m}.groupe(title) ?? title)`]]);
retoucher("src/format.ts", [['(kind === "CRYPTO" ? "Crypto" : kind)', `(${m}.compte(kind) ?? (kind === "CRYPTO" ? "Crypto" : kind))`]]);
retoucher("src/ui/gainsPanel.ts", [['`${qte(position.qty)} ${position.qty > 1 ? "titres" : "titre"}`', `${m}.quantite(position) ?? \`\${qte(position.qty)} \${position.qty > 1 ? "titres" : "titre"}\``]]);
retoucher("src/ui/chartView.ts", [
  ['price === undefined ? "" : eur(price)', `price === undefined ? "" : (${m}.prix(instrument?.isin, price) ?? eur(price))`],
  ["`Dans mon ${nomCompte(current.heldIn)}`", `${m}.badge(current.isin) ?? \`Dans mon \${nomCompte(current.heldIn)}\``],
  ['current.kind === "CRYPTO" ? "Crypto-monnaie" : current.isin', `current.kind === "CRYPTO" ? "Crypto-monnaie" : (${m}.isin(current) ?? current.isin)`],
  ["`Graphique : cours ${selected.label}. Gains : prix Trade Republic.`", `${m}.source(selected.label)`],
  ['title: data.pruConverted ? "Mon prix de revient (converti)" : "Mon prix de revient"', `title: ${m}.pru() ?? "Mon prix de revient"`],
  ["    // At once, so that its times never differ", `    const own = current as any;\n    for (const line of own.niveaux ?? []) current.candles.removePriceLine(line);\n    own.niveaux = (${m}.niveaux(instrument?.isin) ?? []).map((n: any) => current.candles.createPriceLine({ price: n.prix, color: css(n.couleur), lineStyle: LineStyle.Dashed, lineWidth: 1, title: n.nom }));\n    // At once, so that its times never differ`],
]);
retoucher("src/main.ts", [["  // On a clock: with the market closed", `  (window as any).__vigie = {
    state,
    vue: (view: View) => views.show(view),
    async changer(isin: string) {
      dayPanel.close(); alertes.close(); reglages.close();
      document.querySelector<HTMLElement>('#filtreListe [data-f="Tous"]')!.click();
      if (state.scope !== "ALL") document.querySelector<HTMLElement>('#compte [data-c="Tous"]')!.click();
      remember("isin", isin); remember("bilanScope", "ALL");
      dayCurveAt = 0; daySparksAt = 0;
      await Promise.all([showList(), showGains()]);
      open(isin);
      void showDaySparks();
      refreshAll();
      actualites.load().catch(report);
    },
  };
  // On a clock: with the market closed`]]);

const index = readFileSync(join(app, "index.html"), "utf8").replace('<script type="module" src="/src/main.ts"></script>', "").replace("<title>Vigie</title>", "<title>Vigie — maquette : un onglet par courtier</title>").replace("</body>", '<script type="module" src="/maquette/coquille.js"></script>\n</body>');
writeFileSync(join(app, "maquette.html"), index);
const { build } = await import(pathToFileURL(join(depot, "app/node_modules/vite/dist/node/index.js")).href);
await build({ root: app, configFile: false, logLevel: "warn", build: { target: "esnext", outDir: "dist", emptyOutDir: true, assetsInlineLimit: (f) => f.endsWith(".woff2") ? /-latin-\d/.test(f) : undefined, cssCodeSplit: false, modulePreload: false, chunkSizeWarningLimit: 9999, rollupOptions: { input: join(app, "maquette.html"), output: { codeSplitting: false } } } });

let html = readFileSync(join(app, "dist/maquette.html"), "utf8"), css = "", js = "";
for (const f of readdirSync(join(app, "dist/assets"))) { const t = () => readFileSync(join(app, "dist/assets", f), "utf8"); if (f.endsWith(".css")) css += t(); if (f.endsWith(".js")) { if (js) throw Error("Plusieurs scripts"); js = t(); } }
// Le latin suffit : les autres alphabets et les .woff ne sont pas embarqués.
css = css.replace(/@font-face\s*\{[^}]*\}/g, (b) => (b.includes("data:font/woff2") ? b.replace(/,\s*url\([^)]*\.woff\)\s*format\([^)]*\)/g, "") : ""));
html = html.replace(/<link rel="stylesheet"[^>]*>/g, "").replace(/<script type="module"[^>]*><\/script>/g, "").replace("</head>", () => `<style>${css}</style></head>`).replace("</body>", () => `<script type="module">${js.replaceAll("</script", "<\\/script")}</script></body>`);
writeFileSync(join(ici, "../onglets.html"), "<!-- Fichier construit par onglets-src/construire.mjs : ne pas modifier à la main. -->\n".replace(/^/, "<!doctype html>\n") + html.replace(/^<!doctype html>\s*/i, ""));
console.log("onglets.html", Math.round(html.length / 1024), "Ko, scripts externes :", (html.match(/(src|href)="\//g) ?? []).length);
