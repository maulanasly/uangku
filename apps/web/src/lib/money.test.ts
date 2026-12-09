import { describe, expect, it } from 'vitest';
import { caretAfterReformat, formatExact, reformatInput, toInputText } from './money';

describe('exact amounts', () => {
	it('follows each currency grouping and decimals', () => {
		expect(formatExact(412500, 'Rp')).toBe('Rp412.500');
		expect(formatExact(1500000, 'Rp')).toBe('Rp1.500.000');
		expect(formatExact(30.5, '$')).toBe('$30.50');
		expect(formatExact(1234567.891, '$')).toBe('$1,234,567.89');
		expect(formatExact(0, 'Rp')).toBe('Rp0');
		expect(formatExact(-2000, 'Rp')).toBe('-Rp2.000');
		expect(formatExact(1234, '¥')).toBe('¥1,234');
		expect(formatExact(12.5, '€')).toBe('€12.50');
	});
});

describe('amount inputs', () => {
	it('shows stored values grouped', () => {
		expect(toInputText(1500000, 'Rp')).toBe('1.500.000');
		expect(toInputText(18.5, '$')).toBe('18.5');
		expect(toInputText(1234.5, '$')).toBe('1,234.5');
		expect(toInputText(null, 'Rp')).toBe('');
	});

	it('groups Rupiah as it is typed and ignores anything but digits', () => {
		expect(reformatInput('1500000', 'Rp')).toEqual({ text: '1.500.000', value: 1500000 });
		expect(reformatInput('1.500.0000', 'Rp')).toEqual({ text: '15.000.000', value: 15000000 });
		expect(reformatInput('Rp 25,000', 'Rp')).toEqual({ text: '25.000', value: 25000 });
		expect(reformatInput('007', 'Rp')).toEqual({ text: '7', value: 7 });
		expect(reformatInput('', 'Rp')).toEqual({ text: '', value: null });
	});

	it('keeps one decimal mark and two decimals for dollars', () => {
		expect(reformatInput('1234.5', '$')).toEqual({ text: '1,234.5', value: 1234.5 });
		expect(reformatInput('12.', '$')).toEqual({ text: '12.', value: 12 });
		expect(reformatInput('.5', '$')).toEqual({ text: '0.5', value: 0.5 });
		expect(reformatInput('3.14159', '$')).toEqual({ text: '3.14', value: 3.14 });
		// Deleting a digit beside a group separator must not turn it into a decimal mark.
		expect(reformatInput('15,00', '$')).toEqual({ text: '1,500', value: 1500 });
	});

	it('keeps the caret after the same digit when separators move', () => {
		// "1.500|" + "0" typed at the end becomes "15.000|".
		expect(caretAfterReformat('1.5000', 6, '15.000', 'Rp')).toBe(6);
		// Caret after the "1" in "1|500" (typed without separators) stays after the "1".
		expect(caretAfterReformat('1500', 1, '1.500', 'Rp')).toBe(1);
		expect(caretAfterReformat('1234.5', 6, '1,234.5', '$')).toBe(7);
	});
});
