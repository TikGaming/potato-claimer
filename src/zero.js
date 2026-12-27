const isZero = amount => /^[0.,]+$/.test(amount);
// Écran « This is free » d'Epic, sans ligne « Total » : tous les prix affichés doivent valoir 0.
const zeroPrice = text => {
  const prices = [...text.matchAll(/\p{Sc}\s*(\d[\d.,]*)|(\d[\d.,]*)\s*\p{Sc}|\b(\d+[.,]\d{2})\b/gu)];
  return prices.length > 0 && prices.every(p => isZero(p[1] ?? p[2] ?? p[3]));
};
// Vrai seulement si chaque « Total » affiché vaut 0 : au moindre doute, on ne commande pas.
const zeroTotal = text => {
  const totals = text.match(/\btotal\b/gi) || [];
  const amounts = [...text.matchAll(/\btotal\b[^\d]{0,12}(\d[\d.,]*)/gi)];
  return totals.length > 0 && amounts.length === totals.length && amounts.every(a => isZero(a[1]));
};
