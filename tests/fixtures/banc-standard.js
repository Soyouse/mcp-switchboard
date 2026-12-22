// Le BANC des tests de bout en bout : vrai serveur HTTP, vrai client du SDK officiel (meme transport que Claude Code /
// Codex / Gemini), vrai process stdio (faux-serveur.js). Aucun double en memoire. UNE copie, partagee par les fichiers
// `tests/standard*.test.js` : vitest joue les FICHIERS en parallele, jamais les tests d'un meme fichier (22/12/2026 :
// 15 tests en serie dans un seul fichier, ~20 s avant chaque envoi). Chaque fichier a son propre etat (un worker).
import { beforeEach, afterEach } from 'vitest';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import net from 'node:net';
import { fileURLToPath } from 'node:url';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StreamableHTTPClientTransport } from '@modelcontextprotocol/sdk/client/streamableHttp.js';
import { creerStandard } from '../../src/serveur.js';
import { ouvrirSouvenir } from '../../src/souvenir.js';

export const FAUX = path.join(path.dirname(fileURLToPath(import.meta.url)), 'faux-serveur.js');
export const JETON = 'jeton-de-test';
export let dir, port, standard, journal, clients;
// Un fichier de tests qui monte SON standard le confie ici : afterEach l'arrete (un import ne s'affecte pas).
export const poser = (p, s) => { port = p; standard = s; };

export const portLibre = () => new Promise((ok) => { const s = net.createServer().listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => ok(p)); }); });
export const demarres = () => (fs.existsSync(path.join(dir, 'compteur')) ? fs.readFileSync(path.join(dir, 'compteur'), 'utf8').trim().split('\n').filter(Boolean) : []);
export const vivant = (pid) => { try { process.kill(Number(pid), 0); return true; } catch { return false; } };
export const attendre = async (cond, ms = 10000) => { const t = Date.now(); while (!cond()) { if (Date.now() - t > ms) throw new Error('condition jamais vraie'); await new Promise((r) => setTimeout(r, 50)); } };

export async function monter({ graceMs = 60000, serveurs } = {}) {
  port = await portLibre();
  const config = {
    port,
    serveurs: serveurs || { faux: { command: process.execPath, args: [FAUX], env: { FAUX_COMPTEUR: path.join(dir, 'compteur'), FAUX_OUTILS_FICHIER: path.join(dir, 'outils.json') }, cwd: null } },
  };
  journal = [];
  const log = (l) => journal.push(l);
  standard = creerStandard(config, { jeton: JETON, souvenir: ouvrirSouvenir(dir, log), log, graceMs });
  await standard.ecouter();
}

export async function connecter(nom = 'faux', jeton = JETON) {
  const c = new Client({ name: 'test-client', version: '1' });
  const t = new StreamableHTTPClientTransport(new URL(`http://127.0.0.1:${port}/mcp/${nom}`), { requestInit: { headers: { Authorization: `Bearer ${jeton}` } } });
  await c.connect(t);
  clients.push(c);
  return { c, t };
}
export const appel = async (c, name = 'compteur', args = {}) => JSON.parse((await c.callTool({ name, arguments: args })).content[0].text);

beforeEach(() => { dir = fs.mkdtempSync(path.join(os.tmpdir(), 'sb-')); clients = []; });
afterEach(async () => {
  for (const c of clients) await c.close().catch(() => {});
  await standard?.arreter();
  fs.rmSync(dir, { recursive: true, force: true });
});
