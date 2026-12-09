import { auth } from './auth.svelte.js';

/** Matches the API's accepted list and the Flutter app's `supportedSymbols`. */
export const supportedSymbols = ['$', 'Rp', '€', '£', '¥'] as const;

/** Names for pickers, Rupiah first: the app is built around Indonesian receipts. */
export const currencyChoices: { symbol: (typeof supportedSymbols)[number]; name: string }[] = [
	{ symbol: 'Rp', name: 'Indonesian rupiah' },
	{ symbol: '$', name: 'US dollar' },
	{ symbol: '€', name: 'Euro' },
	{ symbol: '£', name: 'British pound' },
	{ symbol: '¥', name: 'Japanese yen' }
];

/** The signed-in account's currency symbol; stored server-side so it follows the user. */
export const currency = {
	get symbol(): string {
		return auth.user?.currency ?? '$';
	},
	set(symbol: string) {
		return auth.updatePreferences({ currency: symbol });
	}
};
