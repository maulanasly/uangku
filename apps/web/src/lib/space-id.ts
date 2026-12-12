/**
 * The space this tab works in: null for personal. Kept apart from the reactive store
 * so the API client can read it without depending on it.
 */
const KEY = 'uangku.space';

function stored(): string | null {
	try {
		// This tab's choice, or the last one made anywhere for a new tab.
		return sessionStorage.getItem(KEY) ?? localStorage.getItem(KEY);
	} catch {
		return null;
	}
}

let id: string | null = stored() || null;

export function spaceId(): string | null {
	return id;
}

export function setSpaceId(next: string | null) {
	id = next;
	try {
		// Empty rather than removed: personal is also a choice this tab made.
		sessionStorage.setItem(KEY, next ?? '');
		localStorage.setItem(KEY, next ?? '');
	} catch {
		// Private browsing without storage: the choice lasts until the page reloads.
	}
}
