#!/usr/bin/env node
// Run with Node 22.16+ and an explicitly selected native release executable.
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';

const timeout = 120_000;
const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');

export function summarize(samples) {
    assert.ok(samples.length && samples.every(ms => Number.isFinite(ms) && ms >= 0));
    const sorted = samples.toSorted((a, b) => a - b);
    const percentile = p => sorted[Math.ceil(p * sorted.length) - 1];
    return { p50: percentile(0.5), p95: percentile(0.95), samples };
}

export function verifyHit(reply, snapshotId, expected) {
    assert.equal(reply.status, 'ok');
    assert.equal(reply.snapshotId, snapshotId);
    const { name, path, source } = expected;
    assert.ok(Array.isArray(reply.data.items) && reply.data.items.length <= 5);
    const hit = reply.data.items.find(item => item.name === name && item.path === path);
    assert.ok(hit, `Missing ${name} in ${path}`);
    assert.equal(hit.contentHash, sha256(source));
    const start = source.indexOf(name);
    assert.ok(start >= 0);
    assert.equal(hit.nameStartByte, start);
    assert.equal(hit.nameEndByte, start + Buffer.byteLength(name));
    assert.ok(typeof hit.id === 'string' && hit.id.length);
    return hit.id;
}

function fixture(i) {
    const name = 'invoice_' + String(i).padStart(5, '0');
    const source = Buffer.from(`// Grüße 🦀\r\npub fn ${name}() -> u32 { ${i} }\r\npub fn run_${i}() -> u32 { ${name}() }\r\n`);
    return { path: `unit_${i}.rs`, name, source };
}

async function withServer(binary, cwd, run) {
    const started = performance.now();
    const child = spawn(binary, ['serve'], { cwd, windowsHide: true, stdio: ['pipe', 'pipe', 'inherit'] });
    const closed = new Promise(resolve => child.once('close', resolve));
    let failed;
    child.once('error', error => { failed = error; });
    child.stdin.on('error', error => { failed = error; });
    const lines = createInterface({ input: child.stdout, crlfDelay: Infinity })[Symbol.asyncIterator]();
    let id = 0;
    function send(message) {
        child.stdin.write(JSON.stringify({ jsonrpc: '2.0', ...message }) + '\n');
    }
    async function request(method, params) {
        const timer = setTimeout(() => child.kill(), timeout);
        try {
            send({ id: ++id, method, params });
            const line = await lines.next();
            if (failed) throw failed;
            assert.ok(!line.done, 'MCP server closed before replying');
            const reply = JSON.parse(line.value);
            assert.equal(reply.jsonrpc, '2.0');
            assert.equal(reply.id, id);
            assert.ok(reply.result && !reply.result.isError, `MCP ${method} failed`);
            return reply.result;
        } finally {
            clearTimeout(timer);
        }
    }
    let completed = false;
    try {
        const protocolVersion = '2025-06-18';
        const init = await request('initialize', { protocolVersion, capabilities: {},
            clientInfo: { name: 'yoke-search-benchmark', version: '1' } });
        assert.equal(init.protocolVersion, protocolVersion);
        send({ method: 'notifications/initialized' });
        const report = await run(performance.now() - started, async args => {
            const result = await request('tools/call', { name: 'ci_find', arguments: args });
            return JSON.parse(result.content[0].text);
        });
        completed = true;
        return report;
    } finally {
        child.stdin.end();
        const timer = setTimeout(() => child.kill(), 5000);
        try {
            const code = await closed;
            if (completed) {
                if (failed) throw failed;
                assert.equal(code, 0, 'MCP server did not exit cleanly');
            }
        } finally {
            clearTimeout(timer);
        }
    }
}

async function benchmark(binary, count, rounds, cwd) {
    const cli = (...args) => JSON.parse(execFileSync(binary, args, { cwd, timeout, windowsHide: true }));
    const files = Array.from({ length: count }, (_, i) => fixture(i));
    for (const file of files) writeFileSync(join(cwd, file.path), file.source);
    function index() {
        const start = performance.now();
        // Request the full coverage report instead of a cursor to a stored artifact.
        const result = cli('index', '--max-bytes', '4000000');
        const ms = performance.now() - start;
        assert.equal(result.status, 'ok');
        assert.equal(result.data.coverage.indexedFiles, count);
        assert.ok(typeof result.snapshotId === 'string' && result.snapshotId.length);
        return { ms, id: result.snapshotId, parsed: result.data.parsedFiles, reused: result.data.reusedFiles };
    }
    const cold = index();
    const warm = index();
    assert.equal(warm.id, cold.id);
    const replacement = { name: 'changed', path: files[0].path, source: Buffer.from('pub fn changed() {}\n') };
    writeFileSync(join(cwd, replacement.path), replacement.source);
    const changed = index();
    assert.notEqual(changed.id, cold.id);
    assert.deepEqual([cold.parsed, warm.parsed, changed.parsed], [count, 0, 1]);
    assert.deepEqual([cold.reused, warm.reused, changed.reused], [0, count, count - 1]);
    return withServer(binary, cwd, async (startupMs, find) => {
        const cliMs = [], mcpMs = [];
        async function pair(file, mcpFirst, snapshotId = cold.id) {
            const args = { query: file.name, snapshotId, limit: 5 };
            const ids = [], elapsed = {};
            for (const mcp of [mcpFirst, !mcpFirst]) {
                const start = performance.now();
                const result = mcp ? await find(args)
                    : cli('find', args.query, '--snapshot', args.snapshotId, '--limit', String(args.limit));
                elapsed[mcp ? 'mcp' : 'cli'] = performance.now() - start;
                ids.push(verifyHit(result, snapshotId, file));
            }
            assert.equal(ids[0], ids[1]);
            return elapsed;
        }
        const firstQueryMs = await pair(files[0], false);
        for (let i = 0; i < rounds; i++) {
            const elapsed = await pair(files[Math.floor(i * count / rounds)], i % 2 === 1);
            cliMs.push(elapsed.cli);
            mcpMs.push(elapsed.mcp);
        }
        const changedQueryMs = await pair(replacement, true, changed.id);
        return {
            kind: 'native-search-v1', platform: process.platform, arch: process.arch, node: process.version,
            binarySha256: sha256(readFileSync(binary)), files: count, rounds,
            indexMs: { cold: cold.ms, unchanged: warm.ms, oneFileChanged: changed.ms },
            startupMs, firstQueryMs, changedQueryMs, cliMs: summarize(cliMs), mcpMs: summarize(mcpMs),
        };
    });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
    const { values } = parseArgs({ options: {
        binary: { type: 'string' }, files: { type: 'string', default: '500' },
        rounds: { type: 'string', default: '30' },
    } });
    assert.ok(values.binary, 'Pass --binary <path to yoke>');
    const files = Number(values.files), rounds = Number(values.rounds);
    assert.ok(Number.isInteger(files) && files >= 10 && files <= 10000, 'Expected 10..10000 files');
    assert.ok(Number.isInteger(rounds) && rounds >= 2 && rounds <= 500, 'Expected 2..500 rounds');
    const root = mkdtempSync(join(tmpdir(), 'yoke-native-search-'));
    try {
        console.log(JSON.stringify(await benchmark(resolve(values.binary), files, rounds, root)));
    } finally {
        rmSync(root, { recursive: true, force: true, maxRetries: 5 });
    }
}
