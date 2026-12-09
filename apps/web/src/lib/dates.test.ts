import { describe, expect, it } from 'vitest';
import {
	axisLabel,
	groupByMonth,
	monthLabel,
	dailyAllowance,
	daysInMonth,
	daysLeftInMonth,
	isoDay,
	isCurrentMonth,
	monthPace,
	monthRange,
	percentChange,
	presetRange,
	shiftMonth
} from './dates.js';

describe('month helpers (parity with SummaryCalculator)', () => {
	it('builds an inclusive month range', () => {
		expect(monthRange(new Date(2026, 11, 15))).toEqual({ from: '2026-12-01', to: '2026-12-31' });
		expect(monthRange(new Date(2026, 1, 1))).toEqual({ from: '2026-02-01', to: '2026-02-28' });
		expect(monthRange(new Date(2028, 1, 1))).toEqual({ from: '2028-02-01', to: '2028-02-29' });
	});

	it('shifts across year boundaries', () => {
		expect(isoDay(shiftMonth(new Date(2026, 0, 1), -1))).toBe('2025-12-01');
		expect(isoDay(shiftMonth(new Date(2026, 11, 1), 2))).toBe('2027-02-01');
	});

	it('counts days in the month and days left including today', () => {
		expect(daysInMonth(new Date(2026, 11, 3))).toBe(31);
		expect(daysLeftInMonth(new Date(2026, 11, 31))).toBe(1);
		expect(daysLeftInMonth(new Date(2026, 11, 1))).toBe(31);
		expect(dailyAllowance(310, new Date(2026, 11, 1))).toBeCloseTo(10);
		expect(dailyAllowance(-50, new Date(2026, 11, 26))).toBeCloseTo(-50 / 6);
	});

	it('detects the current month', () => {
		const now = new Date(2026, 11, 3);
		expect(isCurrentMonth(new Date(2026, 11, 1), now)).toBe(true);
		expect(isCurrentMonth(new Date(2026, 10, 1), now)).toBe(false);
		expect(isCurrentMonth(new Date(2025, 11, 1), now)).toBe(false);
	});
});

describe('presetRange', () => {
	const now = new Date(2026, 11, 3);

	it('matches the Flutter analytics presets', () => {
		expect(presetRange('30d', now)).toEqual({ from: '2026-11-03', to: '2026-12-03' });
		expect(presetRange('90d', now)).toEqual({ from: '2026-09-04', to: '2026-12-03' });
		expect(presetRange('6mo', now)).toEqual({ from: '2026-06-01', to: '2026-12-03' });
		expect(presetRange('thisYear', now)).toEqual({ from: '2026-01-01', to: '2026-12-03' });
		expect(presetRange('allTime', now)).toBeNull();
		expect(presetRange('custom', now)).toBeNull();
	});
});

describe('percentChange', () => {
	it('returns null without a baseline and the signed change otherwise', () => {
		expect(percentChange(100, 0)).toBeNull();
		expect(percentChange(100, 40)).toBeCloseTo(150);
		expect(percentChange(40, 100)).toBeCloseTo(-60);
		expect(percentChange(0, 100)).toBeCloseTo(-100);
	});
});

describe('axisLabel', () => {
	it('labels days and months by name in the reader locale', () => {
		expect(axisLabel('2026-12-03', true, 'en-US')).toBe('Dec 3');
		expect(axisLabel('2026-12-03', true, 'id-ID')).toBe('3 Des');
		expect(axisLabel('2026-03', false, 'en-US')).toBe('Mar');
	});
});

describe('monthPace', () => {
	it('is the elapsed share of the current month and null for other months', () => {
		const now = new Date(2026, 11, 3);
		expect(monthPace(new Date(2026, 11, 1), now)).toBeCloseTo(3 / 31);
		expect(monthPace(new Date(2026, 10, 1), now)).toBeNull();
		expect(monthPace(new Date(2026, 11, 1), new Date(2026, 11, 31))).toBe(1);
	});
});

describe('groupByMonth', () => {
	it('keeps order and totals each local month', () => {
		const at = (y: number, m: number, d: number) => new Date(y, m - 1, d, 12).toISOString();
		const groups = groupByMonth([
			{ date: at(2026, 12, 9), amount: 54300 },
			{ date: at(2026, 12, 1), amount: 77400 },
			{ date: at(2026, 11, 25), amount: 200000 }
		]);
		expect(groups.map((g) => [g.key, g.total, g.items.length])).toEqual([
			['2026-12', 131700, 2],
			['2026-11', 200000, 1]
		]);
		expect(groups[0].label).toBe(monthLabel(new Date(2026, 11, 1)));
		expect(groupByMonth([])).toEqual([]);
	});

	it('keeps income out of the spent total', () => {
		const at = (d: number) => new Date(2026, 11, d, 12).toISOString();
		const [december] = groupByMonth([
			{ date: at(9), amount: 54300, type: 'expense' },
			{ date: at(1), amount: 5000000, type: 'income' }
		]);
		expect([december.total, december.received]).toEqual([54300, 5000000]);
	});
});
