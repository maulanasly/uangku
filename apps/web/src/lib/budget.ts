import type { Budget, CategorySpending } from './types.js';

export interface BudgetProgress {
	/** Sum of the limits in force for the month. */
	totalBudget: number;
	/** Spending that falls inside a budgeted category. */
	budgetedSpent: number;
	/** Spending in categories without a budget, so the totals can be reconciled. */
	unbudgetedSpent: number;
	remaining: number;
	/** budgetedSpent / totalBudget, uncapped; 0 when nothing is budgeted. */
	ratio: number;
}

/**
 * Progress is measured only against budgeted categories. Counting unbudgeted spending
 * would show progress on categories that have no limit at all.
 */
export function budgetProgress(
	categories: CategorySpending[],
	budgets: Budget[]
): BudgetProgress {
	const limits = new Set(budgets.map((b) => b.categoryId));
	let totalBudget = 0;
	for (const budget of budgets) totalBudget += budget.monthlyLimit;

	let budgetedSpent = 0;
	let unbudgetedSpent = 0;
	for (const category of categories) {
		if (limits.has(category.category)) budgetedSpent += category.amount;
		else unbudgetedSpent += category.amount;
	}

	const remaining = totalBudget - budgetedSpent;
	return {
		totalBudget,
		budgetedSpent,
		unbudgetedSpent,
		remaining,
		ratio: totalBudget > 0 ? budgetedSpent / totalBudget : 0
	};
}
