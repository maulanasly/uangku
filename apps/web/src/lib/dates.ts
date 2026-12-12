export type RangePreset = '30d' | '90d' | '6mo' | 'thisYear' | 'allTime' | 'custom';

export interface DateRange {
	from: string;
	to: string;
}

const pad = (n: number) => String(n).padStart(2, '0');

/** Local calendar date as `YYYY-MM-DD`. */
export function isoDay(date: Date): string {
	return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

/** First and last day of a month, mirroring the Flutter dashboard's month navigation. */
export function monthRange(month: Date): DateRange {
	return {
		from: isoDay(new Date(month.getFullYear(), month.getMonth(), 1)),
		to: isoDay(new Date(month.getFullYear(), month.getMonth() + 1, 0))
	};
}

export function shiftMonth(month: Date, delta: number): Date {
	return new Date(month.getFullYear(), month.getMonth() + delta, 1);
}

/** `YYYY-MM` for the budgets API. */
export function monthKey(month: Date): string {
	return `${month.getFullYear()}-${pad(month.getMonth() + 1)}`;
}

export function monthLabel(month: Date): string {
	return month.toLocaleDateString(undefined, { month: 'long', year: 'numeric' });
}

export function isCurrentMonth(month: Date, now = new Date()): boolean {
	return month.getFullYear() === now.getFullYear() && month.getMonth() === now.getMonth();
}

export function daysInMonth(month: Date): number {
	return new Date(month.getFullYear(), month.getMonth() + 1, 0).getDate();
}

/** Days remaining in the month, counting today (matches `SummaryCalculator.daysLeftInMonth`). */
export function daysLeftInMonth(now = new Date()): number {
	const left = daysInMonth(now) - now.getDate() + 1;
	return left < 1 ? 1 : left;
}

/**
 * Share of `month` that has elapsed by the end of today, or null when `month` is not
 * the current month (pace only means something while the month is running).
 */
export function monthPace(month: Date, now = new Date()): number | null {
	if (!isCurrentMonth(month, now)) return null;
	return now.getDate() / daysInMonth(now);
}

/** Daily allowance for the rest of the month, as on the Flutter dashboard pacing card. */
export function dailyAllowance(remaining: number, now = new Date()): number {
	return remaining / daysLeftInMonth(now);
}

/** Presets from the Flutter analytics range chips. Mirrors `AnalyticsRangeNotifier`. */
export function presetRange(preset: RangePreset, now = new Date()): DateRange | null {
	switch (preset) {
		case '30d': {
			const start = new Date(now);
			start.setDate(start.getDate() - 30);
			return { from: isoDay(start), to: isoDay(now) };
		}
		case '90d': {
			const start = new Date(now);
			start.setDate(start.getDate() - 90);
			return { from: isoDay(start), to: isoDay(now) };
		}
		case '6mo':
			return {
				from: isoDay(new Date(now.getFullYear(), now.getMonth() - 6, 1)),
				to: isoDay(now)
			};
		case 'thisYear':
			return { from: isoDay(new Date(now.getFullYear(), 0, 1)), to: isoDay(now) };
		case 'allTime':
			return null;
		case 'custom':
			return null;
	}
}

export const presetLabels: Record<RangePreset, string> = {
	'30d': 'Last 30 days',
	'90d': 'Last 90 days',
	'6mo': 'Last 6 months',
	thisYear: 'This year',
	allTime: 'All time',
	custom: 'Custom'
};

/**
 * Compact axis label in the reader's locale: `Dec 3` or `3 Des` for daily buckets,
 * `Dec` for monthly ones. Numeric `12/3` was ambiguous outside the US.
 */
export function axisLabel(key: string, isDaily: boolean, locale?: string): string {
	const month = Number(key.slice(5, 7));
	if (isDaily) {
		return new Date(Number(key.slice(0, 4)), month - 1, Number(key.slice(8, 10))).toLocaleDateString(
			locale,
			{ month: 'short', day: 'numeric' }
		);
	}
	return new Date(Number(key.slice(0, 4)), month - 1, 1).toLocaleDateString(locale, {
		month: 'short'
	});
}

/** Percentage change against the previous period, or null when there is no baseline. */
export function percentChange(current: number, previous: number): number | null {
	if (previous <= 0) return null;
	return ((current - previous) / previous) * 100;
}

/** Minutes the reader's clock is ahead of UTC. */
export function utcOffset(now = new Date()): number {
	return -now.getTimezoneOffset();
}

export interface MonthGroup<T> {
	/** `YYYY-MM` in local time. */
	key: string;
	label: string;
	/** Money spent: expense rows only. */
	total: number;
	/** Money received: income rows. */
	received: number;
	items: T[];
}

/**
 * Groups items already sorted by date into local calendar months, keeping their order,
 * so a list spanning months shows a subtotal per month instead of one mixed total.
 */
export function groupByMonth<T extends { date: string; amount: number; type?: string }>(
	items: T[]
): MonthGroup<T>[] {
	const groups: MonthGroup<T>[] = [];
	for (const item of items) {
		const date = new Date(item.date);
		const key = `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}`;
		let group = groups.at(-1);
		if (!group || group.key !== key) {
			group = {
				key,
				label: monthLabel(new Date(date.getFullYear(), date.getMonth(), 1)),
				total: 0,
				received: 0,
				items: []
			};
			groups.push(group);
		}
		group.items.push(item);
		if (item.type === 'income') group.received += item.amount;
		else group.total += item.amount;
	}
	return groups;
}
