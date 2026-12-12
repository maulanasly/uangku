import { describe, expect, it } from 'vitest';
import { formatMoney, fromDateInput, toDateInput } from './format';

describe('formatMoney (parity with Flutter money_format_test.dart)', () => {
	it('renders full format below 1000', () => {
		expect(formatMoney(0)).toBe('$0.00');
		expect(formatMoney(1)).toBe('$1.00');
		expect(formatMoney(99.9)).toBe('$99.90');
		expect(formatMoney(999)).toBe('$999');
	});

	it('compacts thousands with K', () => {
		expect(formatMoney(1000)).toBe('$1K');
		expect(formatMoney(1234)).toBe('$1.23K');
		expect(formatMoney(12345)).toBe('$12.3K');
		expect(formatMoney(123456)).toBe('$123K');
	});

	it('compacts millions and billions with M/B', () => {
		expect(formatMoney(1234567)).toBe('$1.23M');
		expect(formatMoney(12345678)).toBe('$12.3M');
		expect(formatMoney(1234567890)).toBe('$1.23B');
	});

	it('uses English suffixes with the currency own decimal mark', () => {
		expect(formatMoney(1234, 'Rp')).toBe('Rp1,23K');
		expect(formatMoney(743000, 'Rp')).toBe('Rp743K');
		expect(formatMoney(1234, '€')).toBe('€1.23K');
		expect(formatMoney(1234567, '£')).toBe('£1.23M');
	});

	it('never shows cents for currencies without them', () => {
		expect(formatMoney(0, 'Rp')).toBe('Rp0');
		expect(formatMoney(950, 'Rp')).toBe('Rp950');
		expect(formatMoney(30.5, 'Rp')).toBe('Rp31');
		expect(formatMoney(99.9, '¥')).toBe('¥100');
	});

	it('handles negative values', () => {
		expect(formatMoney(-1234)).toBe('-$1.23K');
		expect(formatMoney(-1000)).toBe('-$1K');
	});

	it('promotes values that round up to the next tier', () => {
		expect(formatMoney(999999)).toBe('$1M');
	});
});

describe('date inputs', () => {
	it('round-trips a local calendar date', () => {
		expect(toDateInput(fromDateInput('2026-12-03'))).toBe('2026-12-03');
		expect(toDateInput(fromDateInput('2026-01-31'))).toBe('2026-01-31');
	});
});
