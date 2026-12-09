import { describe, expect, it } from 'vitest';
import { amountNote, followsItemsInitially, sameAmount } from './amount';

const money = (n: number) => `Rp${n}`;

describe('transaction amount and items', () => {
	it('treats sub-cent differences as equal', () => {
		expect(sameAmount(0.1 + 0.2, 0.3)).toBe(true);
		expect(sameAmount(77400, 29300)).toBe(false);
	});

	it('keeps a saved total that differs from its items', () => {
		// The Alfamart case: Rp77,400 paid, only three of its items entered.
		expect(followsItemsInitially(true, 77400, 29300, 3)).toBe(false);
		expect(followsItemsInitially(true, 29300, 29300, 3)).toBe(true);
		expect(followsItemsInitially(true, undefined, 0, 0)).toBe(true);
		expect(followsItemsInitially(true, 50000, 0, 0)).toBe(true);
		// The scanner passes false: the printed total wins.
		expect(followsItemsInitially(false, 13000, 13000, 1)).toBe(false);
	});

	it('explains how the amount relates to the items', () => {
		expect(amountNote(100, 0, 0, false, money)).toEqual({ kind: 'none' });
		expect(amountNote(36000, 36000, 1, true, money)).toEqual({
			kind: 'follows',
			text: 'Adds up the item. Change it if the receipt total is different.'
		});
		expect(amountNote(29300, 29300, 3, false, money)).toEqual({
			kind: 'matches',
			text: 'Matches the 3 items.'
		});
		expect(amountNote(77400, 29300, 3, false, money)).toEqual({
			kind: 'differs',
			text: 'Rp48100 more than the 3 items, for example tax, a fee, or items not listed.'
		});
		expect(amountNote(13000, 15000, 1, false, money)).toEqual({
			kind: 'differs',
			text: 'Rp2000 less than the item, for example a discount.'
		});
	});
});
