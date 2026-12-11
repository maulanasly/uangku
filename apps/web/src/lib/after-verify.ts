/**
 * Where someone was going when asked to confirm their email. The link in the message
 * opens a new tab, so this is kept for the whole browser and used once.
 */
const KEY = 'uangku.after-verify';

export function keepDestination(path: string) {
	try {
		localStorage.setItem(KEY, path);
	} catch {
		// Without storage they land on the dashboard.
	}
}

export function takeDestination(): string | null {
	try {
		const path = localStorage.getItem(KEY);
		localStorage.removeItem(KEY);
		return path;
	} catch {
		return null;
	}
}
