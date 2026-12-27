// Check npm's actual inventory after prepack, including platform-specific packlist behavior.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const [archive] = JSON.parse(readFileSync(0, 'utf8'));
const manifest = JSON.parse(readFileSync('package.json', 'utf8'));
assert.equal(archive.name, manifest.name);
assert.equal(archive.version, manifest.version);
const paths = new Set(archive.files.map(file => file.path));

for (const path of paths) {
    if (path.startsWith('docs/validation/')) {
        assert.match(path, /^docs\/validation\/(?:[^/]+\.json|(?:[^/]+\/)*README\.md)$/,
            'Raw validation evidence belongs in the repository: ' + path);
    }
}

for (const file of [manifest.main, manifest.types, ...Object.values(manifest.bin),
    'LICENSE', 'THIRD_PARTY_NOTICES.md', 'workers/python_ast.py', 'workers/viewer.html']) {
    assert.ok(paths.has(file.replace(/^\.\//, '')), 'Missing package entry: ' + file);
}

for (const doc of ['README.md', 'README.de.md', 'SECURITY.md']) {
    assert.ok(paths.has(doc), 'Missing document: ' + doc);
    const links = readFileSync(doc, 'utf8').matchAll(/\]\(([^)#\s]+)(?:#[^)]*)?\)/g);
    for (const [, target] of links) {
        if (!/^[a-z]+:/i.test(target)) {
            assert.ok(paths.has(target.replace(/^\.\//, '')), doc + ' links to missing file: ' + target);
        }
    }
}
console.log(archive.id, paths.size, 'files,', archive.unpackedSize, 'bytes unpacked');
