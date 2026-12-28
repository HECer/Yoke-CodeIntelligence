import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { summarize, verifyHit } from '../benchmarks/native-search.mjs';

test('native search reports nearest-rank percentiles without reordering raw samples', () => {
    const samples = Array.from({ length: 20 }, (_, i) => 20 - i);
    const result = summarize(samples);
    assert.equal(result.p50, 10);
    assert.equal(result.p95, 19);
    assert.equal(result.samples[0], 20);
    for (const invalid of [[], [-1], [Infinity], [NaN]]) assert.throws(() => summarize(invalid));
});

test('native search timings require exact snapshot, Unicode bytes and source identity', () => {
    const source = Buffer.from('// 🦀\r\nfn invoice() {}');
    const expected = { source, path: 'input.rs', name: 'invoice' };
    const item = {
        id: 'target', path: expected.path, name: expected.name,
        contentHash: createHash('sha256').update(source).digest('hex'),
        nameStartByte: 12, nameEndByte: 19,
    };
    const check = (items, overrides) => verifyHit({
        status: 'ok', snapshotId: 'original', data: { items }, ...overrides,
    }, 'original', expected);
    assert.equal(check([{ name: 'invoice_extra' }, item]), 'target');
    assert.throws(() => check([]));
    assert.throws(() => check([item], { snapshotId: 'newer' }));
    assert.throws(() => check([item], { status: 'partial' }));
    assert.throws(() => check(Array(6).fill(item)));
    for (const invalid of [
        { name: 'invoice_extra' }, { path: 'other.rs' }, { id: '' }, { contentHash: 'wrong' },
        { nameStartByte: 10 }, { nameEndByte: 18 },
    ]) assert.throws(() => check([{ ...item, ...invalid }]));
});
