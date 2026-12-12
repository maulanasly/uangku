import { describe, expect, it } from 'vitest';
import { budgetProgress } from './budget';
import type { Budget, CategorySpending } from './types';

const budget = (categoryId: string, monthlyLimit: number): Budget => ({
	id: `b-${categoryId}`,
	categoryId,
	categoryName: categoryId,
	monthlyLimit
});

const spent = (category: string, amount: number): CategorySpending => ({
	category,
	name: category,
	amount
});

describe('budgetProgress', () => {
	it('ignores spending in categories without a budget', () => {
		const progress = budgetProgress(
			[spent('cat_food', 50), spent('cat_transport', 50)],
			[budget('cat_food', 100)]
		);

		expect(progress.totalBudget).toBe(100);
		expect(progress.budgetedSpent).toBe(50);
		expect(progress.unbudgetedSpent).toBe(50);
		expect(progress.remaining).toBe(50);
		expect(progress.ratio).toBe(0.5);
	});

	it('reports an untouched budget when all spending is unbudgeted', () => {
		const progress = budgetProgress([spent('cat_transport', 80)], [budget('cat_food', 100)]);

		expect(progress.budgetedSpent).toBe(0);
		expect(progress.unbudgetedSpent).toBe(80);
		expect(progress.ratio).toBe(0);
		expect(progress.remaining).toBe(100);
	});

	it('goes negative and above 100% when over budget', () => {
		const progress = budgetProgress(
			[spent('cat_food', 150), spent('cat_transport', 25)],
			[budget('cat_food', 100), budget('cat_transport', 50)]
		);

		expect(progress.budgetedSpent).toBe(175);
		expect(progress.remaining).toBe(-25);
		expect(progress.ratio).toBeCloseTo(175 / 150);
	});

	it('handles no budgets at all', () => {
		const progress = budgetProgress([spent('cat_food', 20)], []);
		expect(progress.totalBudget).toBe(0);
		expect(progress.ratio).toBe(0);
		expect(progress.unbudgetedSpent).toBe(20);
		expect(progress.remaining).toBe(0);
	});

	it('handles a zero limit without dividing by zero', () => {
		const progress = budgetProgress([spent('cat_food', 5)], [budget('cat_food', 0)]);
		expect(progress.ratio).toBe(0);
		expect(progress.remaining).toBe(-5);
	});
});
