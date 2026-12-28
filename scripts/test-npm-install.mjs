import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const npm = process.env.npm_execpath;
assert.ok(npm, 'Run via npm run test:package');
const node = process.execPath;
const consumer = mkdtempSync(join(tmpdir(), 'yoke-consumer-'));
try {
    const inventory = execFileSync(node, [npm, 'pack', '--json', '--pack-destination', consumer],
        { maxBuffer: 8 * 1024 * 1024, stdio: ['ignore', 'pipe', 'inherit'] });
    execFileSync(node, ['scripts/check-npm-package.mjs'], { input: inventory, stdio: ['pipe', 'inherit', 'inherit'] });
    const [archive] = JSON.parse(inventory);
    const options = { cwd: consumer, stdio: 'inherit' };
    writeFileSync(join(consumer, 'package.json'), JSON.stringify({ private: true, type: 'module' }));
    execFileSync(node, [npm, 'install', '--ignore-scripts', '--omit=dev', '--no-audit', '--no-fund',
        join(consumer, archive.filename)], options);

    // Compile outside the checkout so its dev dependencies cannot supply missing public types.
    writeFileSync(join(consumer, 'consumer.ts'), `
        import { CodeIntelligence, TextIndex, type Envelope } from '@hecer/code-intelligence';
        const index = new TextIndex('🦀invoice');
        if (index.byte(2) !== 4) throw Error('Incorrect UTF-8 byte offset');
        const engine = new CodeIntelligence('.');
        try {
            const result: Envelope = await engine.invoke('ci_status');
            if (result.status !== 'ok') throw Error(JSON.stringify(result.error));
        } finally {
            engine.close();
        }
    `);
    execFileSync(node, ['node_modules/typescript/bin/tsc', '--strict', '--module', 'nodenext',
        '--target', 'es2023', 'consumer.ts'], options);
    execFileSync(node, ['consumer.js'], options);
} finally {
    rmSync(consumer, { recursive: true, force: true, maxRetries: 3 });
}
