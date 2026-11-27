'use strict';

const assert = require('assert');
const { resolveTierPrice } = require('../website/pricing.js');

function campaign(id, discount, extra) {
  return Object.assign({
    id,
    title: id,
    desc: 'test fixture',
    start: '2026-11-03T00:00:00+08:00',
    end: '2026-11-03T23:59:59+08:00',
    scope: ['individual', 'organization'],
    visible_pages: ['/license.html'],
    banner_color: 'accent',
    cta_text: 'details',
    cta_href: '/license.html',
    countdown: true,
    discount,
    stackable: false,
    priority: 100,
    note: 'test fixture'
  }, extra || {});
}
const tiers = [
  { id: 'personal_noncommercial', price: 0 },
  { id: 'personal_commercial', price: 100 },
  { id: 'small_organization', price: 200 },
  { id: 'enterprise', price: 1000 }
];
function config(campaigns, tierList) { return { campaigns, licenseTiers: tierList || tiers }; }
function request(tierId, at, extra) {
  return Object.assign({ tierId, at, page: '/license.html' }, extra || {});
}
function expected(listPrice, effectivePrice, appliedCampaigns) {
  return { listPrice, effectivePrice, appliedCampaigns };
}

const cases = [
  {
    name: 'window-start-00:00:00-is-inclusive',
    config: config([campaign('inside', { type: 'percent', value: 20 })]),
    request: request('personal_commercial', '2026-11-03T00:00:00+08:00'),
    expected: expected(100, 80, ['inside'])
  },
  {
    name: 'next-day-00:00:00-expired-produces-no-campaign',
    config: config([campaign('expired', { type: 'percent', value: 20 })]),
    request: request('personal_commercial', '2026-11-04T00:00:00+08:00'),
    expected: expected(100, 100, [])
  },
  {
    name: 'window-end-23:59:59-is-inclusive',
    config: config([campaign('last-second', { type: 'percent', value: 20 })]),
    request: request('personal_commercial', '2026-11-03T23:59:59+08:00'),
    expected: expected(100, 80, ['last-second'])
  },
  {
    name: 'scope-mismatch-organization-tier-skips-individual-only',
    config: config([campaign('individual-only', { type: 'percent', value: 20 }, { scope: ['individual'] })]),
    request: request('small_organization', '2026-11-03T12:00:00+08:00'),
    expected: expected(200, 200, [])
  },
  {
    name: 'visible-page-mismatch',
    config: config([campaign('market-only', { type: 'percent', value: 20 }, { visible_pages: ['/market.html'] })]),
    request: request('personal_commercial', '2026-11-03T12:00:00+08:00'),
    expected: expected(100, 100, [])
  },
  {
    name: 'personal_noncommercial-is-permanently-free-and-unaffected',
    config: config([campaign('override-paid', { type: 'override', value: 88 }, { scope: ['all'] })]),
    request: request('personal_noncommercial', '2026-11-03T12:00:00+08:00'),
    expected: expected(0, 0, [])
  },
  {
    name: 'organization-scope-and-amount-hit',
    config: config([campaign('org-amount', { type: 'amount', value: 50 }, { scope: ['organization'] })]),
    request: request('small_organization', '2026-11-03T12:00:00+08:00'),
    expected: expected(200, 150, ['org-amount'])
  },
  {
    name: 'non-stackable-picks-largest-discount',
    config: config([
      campaign('percent-10', { type: 'percent', value: 10 }, { priority: 200 }),
      campaign('override-75', { type: 'override', value: 75 }, { priority: 100 })
    ]),
    request: request('personal_commercial', '2026-11-03T12:00:00+08:00'),
    expected: expected(100, 75, ['override-75'])
  },
  {
    name: 'stackable-percent-then-amount',
    config: config([
      campaign('stack-percent', { type: 'percent', value: 20 }, { stackable: true, priority: 200 }),
      campaign('stack-amount', { type: 'amount', value: 10 }, { stackable: true, priority: 100 })
    ]),
    request: request('personal_commercial', '2026-11-03T12:00:00+08:00'),
    expected: expected(100, 70, ['stack-percent', 'stack-amount'])
  },
  {
    name: 'stackable-override-has-explicit-priority-over-percent',
    config: config([
      campaign('stack-percent-25', { type: 'percent', value: 25 }, { stackable: true, priority: 100 }),
      campaign('stack-override-80', { type: 'override', value: 80 }, { stackable: true, priority: 200 })
    ]),
    request: request('personal_commercial', '2026-11-03T12:00:00+08:00'),
    expected: expected(100, 60, ['stack-override-80', 'stack-percent-25'])
  },
  {
    name: 'amount-discount-is-floored-at-zero',
    config: config([campaign('amount-floor', { type: 'amount', value: 150 })]),
    request: request('personal_commercial', '2026-11-03T12:00:00+08:00'),
    expected: expected(100, 0, ['amount-floor'])
  },
  {
    name: 'all-scope-override-zero-can-make-paid-tier-free',
    config: config([campaign('all-free', { type: 'override', value: 0 }, { scope: ['all'] })]),
    request: request('enterprise', '2026-11-03T12:00:00+08:00'),
    expected: expected(1000, 0, ['all-free'])
  },
  {
    name: 'null-price-tier-is-pending-and-not-discounted',
    config: config([campaign('all-free', { type: 'override', value: 0 }, { scope: ['all'] })],
      [{ id: 'enterprise', price: null }]),
    request: request('enterprise', '2026-11-03T12:00:00+08:00'),
    expected: expected(null, null, [])
  }
];

let passed = 0;
let failed = 0;
for (const testCase of cases) {
  try {
    const actual = resolveTierPrice(testCase.request, testCase.config);
    assert.strictEqual(actual.listPrice, testCase.expected.listPrice, 'listPrice');
    assert.strictEqual(actual.effectivePrice, testCase.expected.effectivePrice, 'effectivePrice');
    assert.deepStrictEqual(actual.appliedCampaigns, testCase.expected.appliedCampaigns, 'appliedCampaigns');
    assert.strictEqual(typeof actual.reason, 'string', 'reason type');
    passed += 1;
    console.log(`PASS ${testCase.name}`);
  } catch (error) {
    failed += 1;
    console.log(`FAIL ${testCase.name}: ${error.message}`);
  }
}
console.log(`NODE_CASES PASS=${passed} FAIL=${failed} TOTAL=${cases.length}`);
process.exitCode = failed === 0 && passed === cases.length ? 0 : 1;
