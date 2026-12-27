(() => {
  const STORE = '%STORE%', CLAIM = %CLAIM%, HOST = '%HOST%', URL_ = %URL%;
  const isTop = window === window.top;
  // La commande Epic s'ouvre dans un cadre, sur un autre sous-domaine d'epicgames.com.
  const checkout = STORE === 'epic' && CLAIM && !isTop && /(^|\.)epicgames\.com$/.test(location.hostname);
  if (!checkout && (!isTop || !('.' + location.hostname).endsWith('.' + HOST))) return;
  let done = false, placed = false, gogBusy = false;
  const finish = m => { if (!done) { done = true; window.ipc.postMessage(m); } };
  let asked = false;
  const askHuman = () => { if (!asked) { asked = true; window.ipc.postMessage('human'); } };
  const mem = sessionStorage;
  const got = () => finish(mem.jgClicked ? 'ok' : 'owned');
  const visible = e => e.getClientRects().length > 0;
  const btn = re => [...document.querySelectorAll('button, [role="button"]')]
    .find(b => !b.disabled && visible(b) && re.test(b.innerText.trim()));

  // Après le clic, on revient sur la page du jeu pour vérifier qu'il est bien possédé.
  const recheck = name => {
    if (Date.now() - mem.jgClicked < 8000) return;
    if (mem.jgChecked) return document.readyState === 'complete' && finish(`fail:${name} n'a pas confirmé l'ajout`);
    mem.jgChecked = 1;
    location.href = URL_;
  };

  function epicCheckout() {
    const text = document.body?.innerText || '';
    const agree = placed && btn(/^i (agree|accept)$/i);
    if (agree) return agree.click();
    if (placed) return;
    const order = (zeroPrice(text) && btn(/^add to library$/i)) || (zeroTotal(text) && btn(/^place order$/i));
    if (order) { placed = true; order.click(); }
  }

  function epic() {
    const nav = document.querySelector('egs-navigation');
    const logged = nav?.getAttribute('isloggedin');
    if (!CLAIM) return logged === 'true' && finish('ok:' + (nav.getAttribute('displayname') || ''));
    if (logged === 'false') return finish('login');
    const cta = document.querySelector('[class*="sidebarBuyButton"]');
    const label = cta?.innerText.trim() || '';
    if (/^in library$/i.test(label)) return got();
    // La date de naissance demandée pour certains jeux reste à saisir par la personne.
    if (document.querySelector('[data-testid="content-gate"]')) return askHuman();
    if (logged === 'true' && /^get$/i.test(label) && !mem.jgClicked) { mem.jgClicked = 1; return cta.click(); }
    if (/^(buy now|add to cart|pre-purchase)$/i.test(label)) return finish("fail:n'est plus gratuit");
  }

  function steam() {
    const id = window.g_AccountID;
    if (id === undefined) return;
    if (!CLAIM) return id > 0 && finish('ok:' + (document.querySelector('#account_pulldown')?.innerText.trim() || ''));
    if (id === 0) return finish('login');
    if (document.querySelector('.game_area_already_owned')) return got();
    if (mem.jgClicked) return recheck('Steam');
    if (!location.pathname.startsWith('/app/') && !location.pathname.startsWith('/sub/')) return;
    // Seul le formulaire « licence gratuite » est utilisé, jamais le panier payant.
    const form = document.querySelector('form[action*="/freelicense/addfreelicense"]');
    if (!form) return document.readyState === 'complete' && finish("fail:n'est plus gratuit");
    mem.jgClicked = Date.now();
    const link = document.querySelector(`a[href*="addToCart"][href*="${form.subid.value}"]`);
    link ? link.click() : form.submit();
  }

  async function gog() {
    if (gogBusy) return;
    gogBusy = true;
    try {
      const get = u => fetch(u, { credentials: 'include' }).then(r => r.json());
      const me = await get('https://menu.gog.com/v1/account/basic');
      if (!CLAIM) return me.isLoggedIn && finish('ok:' + (me.username || ''));
      if (!me.isLoggedIn) return finish('login');
      if ((await get('/giveaway/status')).isClaimed) return got();
      const b = document.querySelector('.giveaway__button button, button.giveaway__button, .giveaway__button');
      if (b && !mem.jgClicked) { mem.jgClicked = 1; b.click(); }
    } finally { gogBusy = false; }
  }

  async function itch() {
    const user = window.I?.current_user;
    if (user === undefined) return;
    if (!CLAIM) return user && finish('ok:' + (user.username || ''));
    if (!user) return finish('login');
    // L'ajout peut ramener à l'accueil d'itch.io : on retourne voir la page du jeu.
    if (location.hostname === HOST) { location.href = URL_; return; }
    if (document.querySelector('.ownership_reason')) return got();
    if (mem.jgClicked) return recheck('itch.io');
    if (document.readyState !== 'complete') return;
    if (location.pathname.includes('/download/')) {
      const claim = document.querySelector('.claim_to_download_box form button');
      if (!claim) return finish('fail:simple téléchargement, rien à ajouter');
      mem.jgClicked = Date.now();
      return claim.click();
    }
    if (mem.jgAsked) return;
    mem.jgAsked = 1;
    // Page de téléchargement gratuite : aucun paiement n'y est possible.
    const body = new URLSearchParams({ csrf_token: document.querySelector('meta[name="csrf_token"]').getAttribute('value') });
    const reply = await fetch(location.pathname.replace(/\/$/, '') + '/download_url', { method: 'POST', body, credentials: 'include' }).then(r => r.json());
    if (!reply.url) return finish("fail:n'est plus gratuit");
    location.href = reply.url;
  }

  function indiegala() {
    if (typeof userIsLogged === 'undefined') return;
    if (!CLAIM) return userIsLogged && finish('ok:');
    if (!userIsLogged) return finish('login');
    if (mem.jgClicked && !mem.jgChecked) return recheck('IndieGala');
    const box = document.querySelector('.developer-product-download-button-cont');
    if (!box || document.readyState !== 'complete') return;
    const add = [...box.querySelectorAll('a, button')].find(a => /add to (your )?library/i.test(a.textContent));
    if (!add) return got();
    if (mem.jgClicked) return recheck('IndieGala');
    mem.jgClicked = Date.now();
    add.click();
  }

  // Signal de fin de commande que le cadre d'Epic envoie à sa propre page.
  if (isTop && STORE === 'epic' && CLAIM) window.addEventListener('message', e => {
    const m = e.data?.message;
    if (/^https:\/\/([\w-]+\.)*epicgames\.com$/.test(e.origin) && m?.name === 'epicPurchase.requestClose' && m.reason === 'WasSuccessful') finish('ok');
  });
  const step = checkout ? epicCheckout : { epic, steam, gog, itch, indiegala }[STORE];
  setInterval(() => { if (!done) Promise.resolve().then(step).catch(() => {}); }, 1500);
})();
