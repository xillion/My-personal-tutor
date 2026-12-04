#!/usr/bin/env node
// `just tts-setup` (T-108.4, ADR-29): venv помощника Piper и голоса для озвучки курсов.
// Ничего не ставит в приложение: piper-tts и espeak-ng нужны только автору курса.
import { spawnSync } from 'node:child_process';
import path from 'node:path';

const windows = process.platform === 'win32';
const python = process.env.MPTC_SETUP_PYTHON ?? (windows ? 'python' : 'python3');
const venv = '.venv-tts';
const venvPython = windows
  ? path.join(venv, 'Scripts', 'python.exe')
  : path.join(venv, 'bin', 'python');

function run(step, command, args) {
  const result = spawnSync(command, args, { stdio: 'inherit' });
  if (result.error || result.status !== 0) {
    const reason = result.error ? `: ${result.error.message}` : '';
    console.error(`tts-setup: ${step} failed${reason}`);
    process.exit(result.status ?? 1);
  }
}

run('python -m venv', python, ['-m', 'venv', venv]);
run('pip install', venvPython, ['-m', 'pip', 'install', '-r', 'tools/mptc-tts/requirements.txt']);
run('fetch_voices.py', venvPython, [
  '-I',
  'tools/mptc-tts/fetch_voices.py',
  '--dir',
  '.mptc-voices',
]);

const pythonPath = path.resolve(venvPython);
const voicesPath = path.resolve('.mptc-voices');
console.log(`MPTC_PYTHON=${pythonPath}`);
console.log(`MPTC_TTS_VOICES=${voicesPath}`);
console.log(`sh: export MPTC_PYTHON="${pythonPath}" MPTC_TTS_VOICES="${voicesPath}"`);
console.log(`PowerShell: $env:MPTC_PYTHON="${pythonPath}"; $env:MPTC_TTS_VOICES="${voicesPath}"`);
