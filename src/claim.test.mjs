// Simule les pages (faux DOM) : prouve quels clics partent et quels résultats sortent.
import { readFileSync } from 'node:fs'; import vm from 'node:vm'; import assert from 'node:assert';
const src = readFileSync('src/zero.js','utf8') + readFileSync('src/claim.js','utf8');
function run(store, host, claim, page, top = true) {
  const out = [], ls = []; let tick; const mem = {};
  const w = { ipc: { postMessage: m => out.push(m) }, addEventListener: (_, f) => ls.push(f), g_AccountID: page.id, I: page.I };
  w.top = top ? w : {};
  const b = page.buttons || [];
  const doc = { readyState: 'complete', body: { innerText: page.text || '' }, querySelectorAll: () => b, querySelector: q => page.q?.[q] ?? null };
  const ctx = { window: w, document: doc, location: page.loc = { hostname: host, pathname: page.path || '/', href: 'x' }, sessionStorage: mem, URLSearchParams, userIsLogged: page.logged, setInterval: f => tick = f, Date, Promise, fetch: async u => ({ json: async () => page.api[u] }) };
  vm.runInNewContext(src.replaceAll('%STORE%', store).replaceAll('%HOST%', page.host).replaceAll('%URL%', '"url-du-jeu"').replaceAll('%CLAIM%', claim), ctx);
  return { out, mem, msg: e => ls.forEach(f => f(e)), tick: async () => { tick?.(); await new Promise(r => setTimeout(r, 5)); } };
}
const mk = t => { const b = { innerText: t, n: 0, disabled: false, click() { b.n++; }, getClientRects: () => [1] }; return b; };
const E = 'store.epicgames.com', nav = l => ({ getAttribute: a => a === 'isloggedin' ? l : 'Moi' });
let g = mk('Get'), r = run('epic', E, true, { host: E, q: { 'egs-navigation': nav('true'), '[class*="sidebarBuyButton"]': g } });
await r.tick(); await r.tick(); assert.equal(g.n, 1); assert.deepEqual(r.out, []);
r.msg({ origin: 'https://evil.com', data: { message: { name: 'epicPurchase.requestClose', reason: 'WasSuccessful' } } }); assert.deepEqual(r.out, []);
r.msg({ origin: 'https://payment-website-pci.ol.epicgames.com', data: { message: { name: 'epicPurchase.requestClose', reason: 'WasSuccessful' } } }); assert.deepEqual(r.out, ['ok']);
g = mk('Get'); r = run('epic', E, true, { host: E, q: { 'egs-navigation': nav('true'), '[class*="sidebarBuyButton"]': g, '[data-testid="content-gate"]': {} } });
await r.tick(); await r.tick(); assert.equal(g.n, 0); assert.deepEqual(r.out, ['human']);
for (const [l, x] of [['In Library', 'owned'], ['Buy Now', "fail:n'est plus gratuit"]]) { r = run('epic', E, true, { host: E, q: { 'egs-navigation': nav('true'), '[class*="sidebarBuyButton"]': mk(l) } }); await r.tick(); assert.deepEqual(r.out, [x]); }
for (const [text, n] of [['Total €0.00', 1], ['Total €9.99', 0], ['', 0]]) { const p = mk('Place Order'); r = run('epic', 'pay.epicgames.com', true, { host: E, text, buttons: [p] }, false); await r.tick(); await r.tick(); assert.equal(p.n, n, text); }
const p = mk('Place Order'); r = run('epic', 'pay.epicgames.com', false, { host: E, text: 'Total €0.00', buttons: [p] }, false); await r.tick(); assert.equal(p.n, 0);
for (const [text, n] of [['UNBEATABLE CA$0.00 This is free.', 1], ['UNBEATABLE CA$9.99', 0], ['This is free.', 0]]) { const a = mk('Add to library'); r = run('epic', 'pay.epicgames.com', true, { host: E, text, buttons: [a] }, false); await r.tick(); await r.tick(); assert.equal(a.n, n, text); }
const S = 'store.steampowered.com', F = 'form[action*="/freelicense/addfreelicense"]', link = mk('');
r = run('steam', S, true, { host: S, id: 5, path: '/app/1', q: { [F]: { subid: { value: '7' } }, 'a[href*="addToCart"][href*="7"]': link } }); await r.tick(); await r.tick(); assert.equal(link.n, 1); assert.deepEqual(r.out, []);
r = run('steam', S, true, { host: S, id: 5, path: '/app/1' }); await r.tick(); assert.deepEqual(r.out, ["fail:n'est plus gratuit"]);
r = run('steam', S, true, { host: S, id: 5, path: '/app/1', q: { '.game_area_already_owned': {} } }); await r.tick(); assert.deepEqual(r.out, ['owned']);
const G = 'www.gog.com', me = 'https://menu.gog.com/v1/account/basic', gb = mk('Add to library'), page = { host: G, api: { [me]: { isLoggedIn: true, username: 'a' }, '/giveaway/status': { isClaimed: false } }, q: { '.giveaway__button button, button.giveaway__button, .giveaway__button': gb } };
r = run('gog', G, true, page); await r.tick(); await r.tick(); assert.equal(gb.n, 1); page.api['/giveaway/status'].isClaimed = true; await r.tick(); assert.deepEqual(r.out, ['ok']);
r = run('gog', 'evil.com', true, page); await r.tick(); assert.deepEqual(r.out, []);
const IO = { host: 'itch.io', I: { current_user: { username: 'a' } } }, meta = { getAttribute: () => 'jeton' };
r = run('itch', 'auteur.itch.io', true, { ...IO, I: { current_user: null } }); await r.tick(); assert.deepEqual(r.out, ['login']);
let ip = { ...IO, path: '/jeu', q: { 'meta[name="csrf_token"]': meta }, api: { '/jeu/download_url': { url: 'telechargement' } } };
r = run('itch', 'auteur.itch.io', true, ip); await r.tick(); assert.equal(ip.loc.href, 'telechargement'); assert.deepEqual(r.out, []);
let cb = mk('Claim'); ip = { ...IO, path: '/jeu/download/x', q: { '.claim_to_download_box form button': cb } };
r = run('itch', 'auteur.itch.io', true, ip); await r.tick(); await r.tick(); assert.equal(cb.n, 1); assert.deepEqual(r.out, []);
r.mem.jgClicked = Date.now() - 9000; await r.tick(); assert.equal(ip.loc.href, 'url-du-jeu'); await r.tick(); assert.deepEqual(r.out, ["fail:itch.io n'a pas confirmé l'ajout"]);
r = run('itch', 'auteur.itch.io', true, { ...IO, path: '/jeu/download/x' }); await r.tick(); assert.deepEqual(r.out, ['fail:simple téléchargement, rien à ajouter']);
r = run('itch', 'auteur.itch.io', true, { ...IO, q: { '.ownership_reason': {} } }); await r.tick(); assert.deepEqual(r.out, ['owned']);
r = run('itch', 'fauxitch.io', true, { ...IO, I: { current_user: null } }); await r.tick(); assert.deepEqual(r.out, []);
const IG = { host: 'indiegala.com', logged: true }, ib = mk(''); ib.textContent = 'ADD TO LIBRARY'; const bx = b => ({ '.developer-product-download-button-cont': { querySelectorAll: () => b } });
r = run('indiegala', 'freebies.indiegala.com', true, { ...IG, logged: false }); await r.tick(); assert.deepEqual(r.out, ['login']);
r = run('indiegala', 'freebies.indiegala.com', true, { ...IG, q: bx([ib]) }); await r.tick(); await r.tick(); assert.equal(ib.n, 1); assert.deepEqual(r.out, []);
r = run('indiegala', 'freebies.indiegala.com', true, { ...IG, q: bx([]) }); await r.tick(); assert.deepEqual(r.out, ['owned']);
console.log('claim ok');
