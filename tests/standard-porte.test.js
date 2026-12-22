// Le STANDARD de bout en bout, la PORTE : jeton, origine, variables, commandes du service, adresse, session inconnue.
import { test, expect } from 'vitest';
import path from 'node:path';
import { creerStandard } from '../src/serveur.js';
import { ouvrirSouvenir } from '../src/souvenir.js';
import { FAUX, JETON, appel, attendre, connecter, demarres, dir, monter, port, portLibre, poser } from './fixtures/banc-standard.js';

test('SECURITE : sans jeton, faux jeton ou origine etrangere => refuse', async () => {
  await monter();
  const url = `http://127.0.0.1:${port}/mcp/faux`;
  const init = JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'x', version: '1' } } });
  const h = { 'content-type': 'application/json', accept: 'application/json, text/event-stream' };
  expect((await fetch(url, { method: 'POST', headers: h, body: init })).status).toBe(401);
  expect((await fetch(url, { method: 'POST', headers: { ...h, authorization: 'Bearer faux' }, body: init })).status).toBe(401);
  expect((await fetch(url, { method: 'POST', headers: { ...h, authorization: `Bearer ${JETON}`, origin: 'https://site-malveillant.example' }, body: init })).status).toBe(403);
  expect(demarres().length, 'aucune requete refusee n a allume quoi que ce soit').toBe(0);
});

test('${VAR} de la definition developpes comme Claude Code avant le lancement', async () => {
  process.env.SB_TEST_DIR = dir;
  try {
    await monter({ serveurs: { faux: { command: process.execPath, args: [FAUX], env: { FAUX_COMPTEUR: '${SB_TEST_DIR}/compteur', FAUX_OUTILS_FICHIER: '${SB_ABSENTE:-' + path.join(dir, 'outils.json') + '}' }, cwd: null } } });
    const { c } = await connecter();
    await appel(c);
    expect(demarres().length, 'le compteur a ete ecrit au chemin DEVELOPPE').toBeGreaterThan(0);
  } finally { delete process.env.SB_TEST_DIR; }
});

test('/relire rend la liste APRES relecture, /arreter repond PUIS appelle l arret', async () => {
  let relu = 0, arrete = 0;
  const port = await portLibre();
  const config = { port, serveurs: { faux: { command: process.execPath, args: [FAUX], env: {}, cwd: null } } };
  const standard = creerStandard(config, { jeton: JETON, souvenir: ouvrirSouvenir(dir, () => {}), log: () => {}, surRelire: () => { relu++; config.serveurs.ajoute = config.serveurs.faux; }, surArret: () => { arrete++; } });
  poser(port, standard);
  await standard.ecouter();
  const h = { authorization: `Bearer ${JETON}` };
  const r = await fetch(`http://127.0.0.1:${port}/relire`, { method: 'POST', headers: h });
  expect(await r.json()).toEqual({ serveurs: ['faux', 'ajoute'] });
  expect(relu).toBe(1);
  const a = await fetch(`http://127.0.0.1:${port}/arreter`, { method: 'POST', headers: h });
  expect(a.status).toBe(202);
  expect((await a.json()).pid).toBe(process.pid);
  await attendre(() => arrete === 1);
  expect((await fetch(`http://127.0.0.1:${port}/relire`, { method: 'POST' })).status, 'sans jeton : refuse').toBe(401);
});

test('adresse d ecoute DECLAREE (hote) : le standard y ecoute et accepte ce Host', async () => {
  const port = await portLibre();
  const standard = creerStandard({ port, hote: '127.0.0.2', serveurs: {} }, { jeton: JETON, souvenir: ouvrirSouvenir(dir, () => {}), log: () => {} });
  poser(port, standard);
  try { await standard.ecouter(); } catch (e) { if (e?.code === 'EADDRNOTAVAIL') return; throw e; } // OS sans 127/8 complet (macOS) : rien a prouver ici
  const r = await fetch(`http://127.0.0.2:${port}/sante`, { headers: { authorization: `Bearer ${JETON}` } });
  expect(r.status).toBe(200);
});

test('session inconnue (ex. standard redemarre) => 404, le client peut recommencer', async () => {
  await monter();
  const r = await fetch(`http://127.0.0.1:${port}/mcp/faux`, { method: 'POST', headers: { 'content-type': 'application/json', accept: 'application/json, text/event-stream', authorization: `Bearer ${JETON}`, 'mcp-session-id': 'inconnue' }, body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/list' }) });
  expect(r.status).toBe(404);
});
