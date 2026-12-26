import { readdirSync, existsSync, mkdtempSync, readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export function appImageLayout(config, linux, cargoPackageName) {
  return { binaryName: linux.mainBinaryName ?? config.mainBinaryName ?? cargoPackageName,
    resourceName: linux.productName ?? config.productName ?? cargoPackageName };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {

const directory = path.resolve(process.argv[2]);
const images = readdirSync(directory).filter(name => name.endsWith('.AppImage'));
if (images.length !== 1) throw new Error('Expected exactly one AppImage.');
const staging = mkdtempSync(path.join(tmpdir(), 'converter-appimage-'));
execFileSync(path.join(directory, images[0]), ['--appimage-extract'], { cwd: staging, stdio: 'ignore' });
const appdir = path.join(staging, 'squashfs-root');
const config = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url)));
const linux = JSON.parse(readFileSync(new URL('../src-tauri/tauri.linux.conf.json', import.meta.url)));
const cargo = readFileSync(new URL('../src-tauri/Cargo.toml', import.meta.url), 'utf8');
const cargoPackageName = cargo.match(/^name\s*=\s*"([^"]+)"/m)?.[1];
if (!cargoPackageName) throw new Error('Cargo package name is missing.');
const { binaryName, resourceName } = appImageLayout(config, linux, cargoPackageName);
if (!existsSync(path.join(appdir, 'usr/bin', binaryName))) throw new Error(`AppImage is missing main executable ${binaryName}.`);
const tools = path.join(appdir, 'usr/bin');
for (const name of ['converter-ffmpeg', 'converter-ffprobe']) {
  const tool = path.join(tools, name);
  if (!existsSync(tool)) throw new Error(`AppImage is missing ${name}.`);
  execFileSync(tool, ['-version'], { stdio: 'ignore' });
}
console.log('Extracted AppImage builds, main executable, and media tools verified.');
}