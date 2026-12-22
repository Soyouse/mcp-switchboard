// Le STANDARD de bout en bout, les FENETRES : ce que l'operateur a demande, « ca marche comme aujourd'hui », en moins
// lourd. Banc partage : fixtures/banc-standard.js ; suite : standard-fin.test.js, standard-porte.test.js.
import { test, expect } from 'vitest';
import fs from 'node:fs';
import path from 'node:path';
import { ToolListChangedNotificationSchema } from '@modelcontextprotocol/sdk/types.js';
import { appel, attendre, connecter, demarres, dir, monter } from './fixtures/banc-standard.js';

test('premiere fenetre (aucun souvenir) : le serveur s allume, outils et appel identiques au stdio', async () => {
  await monter();
  const { c } = await connecter();
  expect(demarres().length, 'sans souvenir, le handshake allume le serveur (comme avant)').toBe(1);
  expect((await c.listTools()).tools.map((t) => t.name)).toEqual(['compteur']);
  expect(c.getInstructions(), 'le serveur a vu le VRAI client').toBe('client=test-client');
  expect((await appel(c)).etat).toBe(1);
});

test('fenetre suivante (souvenir present) : AUCUN serveur allume tant qu aucun outil n est appele', async () => {
  await monter();
  await (await connecter()).c.listTools();
  const avant = demarres().length;
  const { c } = await connecter();
  expect((await c.listTools()).tools.map((t) => t.name), 'la liste vient du souvenir, mot pour mot').toEqual(['compteur']);
  expect(c.getInstructions(), 'les instructions aussi').toBe('client=test-client');
  expect(demarres().length, 'rien de neuf allume').toBe(avant);
  expect((await appel(c)).etat, 'le premier appel allume SON serveur et repond').toBe(1);
  expect(demarres().length).toBe(avant + 1);
});

test('ISOLATION : deux fenetres = deux serveurs, chacune son propre etat (jamais partage)', async () => {
  await monter();
  const a = (await connecter()).c;
  const b = (await connecter()).c;
  const ra = await appel(a);
  const rb = await appel(b);
  expect(ra.pid).not.toBe(rb.pid);
  expect([ra.etat, rb.etat], 'chaque fenetre voit SON compteur').toEqual([1, 1]);
  expect((await appel(a)).etat).toBe(2);
});

test('4 fenetres en parallele, chacune un appel lent : aucune n attend les autres', async () => {
  await monter();
  const cs = [];
  for (let i = 0; i < 4; i++) cs.push((await connecter()).c);
  const t0 = Date.now();
  const r = await Promise.all(cs.map((c) => appel(c, 'lent', { ms: 800 })));
  expect(new Set(r.map((x) => x.pid)).size).toBe(4);
  expect(Date.now() - t0, 'en parallele (4 x 800 ms en serie depasserait 3 s)').toBeLessThan(3000);
});

test('souvenir PERIME : la liste vivante differente est corrigee et le client prevenu (list_changed)', async () => {
  fs.writeFileSync(path.join(dir, 'outils.json'), JSON.stringify([{ name: 'compteur', inputSchema: { type: 'object' } }]));
  await monter();
  await (await connecter()).c.listTools();
  fs.writeFileSync(path.join(dir, 'outils.json'), JSON.stringify([{ name: 'compteur', inputSchema: { type: 'object' } }, { name: 'nouveau', inputSchema: { type: 'object' } }]));
  const { c } = await connecter();
  let prevenu = false;
  c.setNotificationHandler(ToolListChangedNotificationSchema, () => { prevenu = true; });
  expect((await c.listTools()).tools.map((t) => t.name), 'avant usage : le souvenir').toEqual(['compteur']);
  await appel(c);
  await attendre(() => prevenu);
  expect((await c.listTools()).tools.map((t) => t.name), 'apres : la liste VIVANTE').toEqual(['compteur', 'nouveau']);
});
