import { auth } from './auth.svelte.js';

/** Matches the API's accepted list and the Flutter app's `supportedSymbols`. */
export const supportedSymbols = ['$', 'Rp', '€', '£', '¥'] as const;

/** The signed-in account's currency symbol; stored server-side so it follows the user. */
export const currency = {
	get symbol(): string {
		return auth.user?.currency ?? '$';
	},
	set(symbol: string) {
		return auth.updatePreferences({ currency: symbol });
	}
};
