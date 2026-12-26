import { afterEach, describe, test as it } from './test-runner.mjs';
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { copyResources, resourcePlan } from './bundle-resources.mjs';

const temporary = [];
function fixture() {
  const root = mkdtempSync(path.join(os.tmpdir(), 'converter-bundle-'));
  temporary.push(root);
  const write = (name) => {
    const file = path.join(root, name);
    mkdirSync(path.dirname(file), { recursive: true });
    writeFileSync(file, name);
  };
  // Create minimal test fixtures for native Rust engine (no Python)
  for (const file of ['bin/ffmpeg-x86_64-pc-windows-msvc.exe', 'bin/ffprobe-x86_64-pc-windows-msvc.exe']) write(file);
  const config = { bundle: {
    resources: {},
    externalBin: [],
  } };
  return { root, config };
}
afterEach(() => {
  for (const root of temporary.splice(0)) {
    if (path.dirname(path.resolve(root)) !== path.resolve(os.tmpdir())) throw new Error('Invalid test cleanup path');
    rmSync(root, { recursive: true, force: true });
  }
});

describe('portable bundle resources', () => {
  it('handles empty resources configuration for native Rust engine', () => {
    const { root, config } = fixture();
    config.bundle.externalBin = ['bin/ffmpeg', 'bin/ffprobe'];
    const destination = path.join(root, 'output');
    copyResources(resourcePlan(root, config), destination);
    // Native engine copies only the external binaries (no Python resources)
    assert.equal(existsSync(destination), true);
    assert.equal(existsSync(path.join(destination, 'ffmpeg.exe')), true);
  });
  it('handles empty resources pattern', () => {
    const { root, config } = fixture();
    config.bundle.resources['empty/*.wasm'] = 'empty/';
    assert.throws(() => resourcePlan(root, config), /matched no files/);
  });
  it('validates external binaries when missing', () => {
    // Create fixture without ffmpeg binary to test the missing case
    const root = mkdtempSync(path.join(os.tmpdir(), 'converter-bundle-'));
    temporary.push(root);
    const config = { bundle: { resources: {}, externalBin: ['bin/ffmpeg'] } };
    try {
      assert.throws(() => resourcePlan(root, config), /Missing Windows sidecar/);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });
});