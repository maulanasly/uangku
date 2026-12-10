import { auth } from './auth.svelte.js';
import { spaces } from './spaces.svelte.js';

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

/** The symbol amounts are shown in: the group's, or the account's own. */
export const currency = {
	get symbol(): string {
		return spaces.group?.currency ?? this.personal;
	},
	/** The account's own, whatever space is open. */
	get personal(): string {
		return auth.user?.currency ?? '$';
	},
	set(symbol: string) {
		return auth.updatePreferences({ currency: symbol });
	}
};
