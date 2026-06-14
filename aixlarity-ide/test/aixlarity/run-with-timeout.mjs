import { spawn, spawnSync } from 'node:child_process';

const [timeoutMsRaw, command, ...args] = process.argv.slice(2);
const timeoutMs = Number(timeoutMsRaw);

if (!Number.isFinite(timeoutMs) || timeoutMs <= 0 || !command) {
	console.error('Usage: node test/aixlarity/run-with-timeout.mjs <timeout-ms> <command> [...args]');
	process.exit(2);
}

const child = spawn(command, args, {
	stdio: 'inherit',
	detached: process.platform !== 'win32',
	env: process.env,
});

let timedOut = false;

function stopChild() {
	if (!child.pid) {
		return;
	}
	if (process.platform === 'win32') {
		spawnSync('taskkill', ['/pid', String(child.pid), '/T', '/F'], { stdio: 'ignore' });
		return;
	}
	try {
		process.kill(-child.pid, 'SIGTERM');
		setTimeout(() => {
			try {
				process.kill(-child.pid, 'SIGKILL');
			} catch {
				// The process group already exited.
			}
		}, 2_000).unref();
	} catch {
		// The process group already exited.
	}
}

const timer = setTimeout(() => {
	timedOut = true;
	console.error(`Command timed out after ${timeoutMs}ms: ${[command, ...args].join(' ')}`);
	stopChild();
}, timeoutMs);

for (const signal of ['SIGINT', 'SIGTERM']) {
	process.on(signal, () => {
		stopChild();
		process.kill(process.pid, signal);
	});
}

child.on('exit', (code, signal) => {
	clearTimeout(timer);
	if (timedOut) {
		process.exit(124);
	}
	if (signal) {
		process.kill(process.pid, signal);
		return;
	}
	process.exit(code ?? 1);
});
