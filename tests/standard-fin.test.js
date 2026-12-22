// Le STANDARD de bout en bout, les FINS : fenetre fermee ou disparue, serveur qui plante, lancement impossible.
import { test, expect } from 'vitest';
import fs from 'node:fs';
import path from 'node:path';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StreamableHTTPClientTransport } from '@modelcontextprotocol/sdk/client/streamableHttp.js';
import { JETON, appel, attendre, clients, connecter, dir, monter, port, standard, vivant } from './fixtures/banc-standard.js';

test('fenetre fermee proprement (DELETE) : son serveur est arrete', async () => {
  await monter();
  const { c, t } = await connecter();
  const { pid } = await appel(c);
  await t.terminateSession();
  await attendre(() => !vivant(pid));
  expect(standard.sessions.size).toBe(0);
});

test('fenetre partie SANS rien dire : apres le delai de grace, session et serveur termines', async () => {
  await monter({ graceMs: 300 });
  const { c, t } = await connecter();
  const { pid } = await appel(c);
  await t.close(); // ferme les flux sans DELETE (= Claude Code / Gemini, mesure 17/10/2026)
  await attendre(() => !vivant(pid));
  expect(standard.sessions.size).toBe(0);
});

test('serveur qui plante : la requete recoit une ERREUR, la suivante le relance et marche', async () => {
  await monter();
  const { c } = await connecter();
  const avant = (await appel(c)).pid;
  await expect(c.callTool({ name: 'mourir', arguments: {} })).rejects.toThrow(/arrete/);
  await attendre(() => !vivant(avant));
  const apres = await appel(c);
  expect(apres.pid).not.toBe(avant);
  expect(apres.etat, 'etat neuf, comme un serveur relance').toBe(1);
});

test('commande introuvable : l appel recoit l erreur NOMMEE, jamais un silence', async () => {
  fs.writeFileSync(path.join(dir, 'outils.json'), '[]');
  await monter({ serveurs: { casse: { command: 'commande-qui-n-existe-pas-xyz', args: [], env: {}, cwd: null } } });
  const c = new Client({ name: 'test-client', version: '1' });
  const t = new StreamableHTTPClientTransport(new URL(`http://127.0.0.1:${port}/mcp/casse`), { requestInit: { headers: { Authorization: `Bearer ${JETON}` } } });
  clients.push(c);
  await expect(c.connect(t)).rejects.toThrow(/introuvable|ENOENT|allumer/);
});

test('lancement qui ECHOUE apres coup (chemin absolu inexistant) : erreur nommee immediate, jamais une attente', async () => {
  // Voie du noyau, identique sur les 3 OS : spawn accepte, puis 'error' ENOENT sans 'exit' (doc Node).
  // MESURE 17/10/2026 sous Linux : sans traitement de 'error', la fenetre attendait 60 s une reponse fantome.
  await monter({ serveurs: { mort: { command: path.join(dir, 'inexistant', 'serveur.exe'), args: [], env: {}, cwd: null } } });
  const c = new Client({ name: 'test-client', version: '1' });
  const t = new StreamableHTTPClientTransport(new URL(`http://127.0.0.1:${port}/mcp/mort`), { requestInit: { headers: { Authorization: `Bearer ${JETON}` } } });
  clients.push(c);
  const t0 = Date.now();
  await expect(c.connect(t)).rejects.toThrow(/lancement impossible|ENOENT/);
  expect(Date.now() - t0, 'refus immediat').toBeLessThan(5000);
});
