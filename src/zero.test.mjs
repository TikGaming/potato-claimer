// node src/zero.test.mjs
import { readFileSync } from 'node:fs';
import assert from 'node:assert';
const { zeroTotal, zeroPrice } = new Function(readFileSync(new URL('./zero.js', import.meta.url), 'utf8') + ';return { zeroTotal, zeroPrice }')();
for (const ok of ['Price\n€19.99\nSale Discount\n-€19.99\nTotal\n€0.00', 'Total : 0,00 €', 'Subtotal €19.99\nTOTAL $0'])
  assert(zeroTotal(ok), ok);
for (const no of ['', 'Price €0.00', 'Total\n€19.99', 'Total €0.50', 'Total €0.00\nTotal €4.99', 'Total due today after taxes €0.00', 'Total €0.00 Total'])
  assert(!zeroTotal(no), no);
for (const ok of ['UNBEATABLE\nCA$0.00\nThis is free.', '0,00 €\nyou are over 18', 'CHF 0.00'])
  assert(zeroPrice(ok), ok);
for (const no of ['', 'This is free. over 18', 'CA$9.99', '€0.00 then €4.99', '9,99 zł', '0,00 € puis 5 €', '0.00 CHF 12.50 CHF'])
  assert(!zeroPrice(no), no);
console.log('ok');
