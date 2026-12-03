<script lang="ts">
	import { api } from '#lib/api.js';
	import { budgetProgress } from '#lib/budget.js';
	import { currency } from '#lib/currency.svelte.js';
	import BudgetBar from '#lib/components/BudgetBar.svelte';
	import {
		dailyAllowance,
		isCurrentMonth,
		monthKey,
		monthLabel,
		monthRange,
		shiftMonth
	} from '#lib/dates.js';
	import { formatMoney } from '#lib/format.js';
	import type { Budget, Spending } from '#lib/types.js';

	const now = new Date();
	let month = $state(new Date(now.getFullYear(), now.getMonth(), 1));
	let budgets = $state<Budget[]>([]);
	let spending = $state<Spending | null>(null);
	let loading = $state(true);
	let error = $state<string | null>(null);

	const range = $derived(monthRange(month));
	const key = $derived(monthKey(month));
	const totalSpent = $derived(spending?.total ?? 0);
	// Progress counts only categories that have a budget for this month.
	const progress = $derived(budgetProgress(spending?.categories ?? [], budgets));
	const allowance = $derived(
		isCurrentMonth(month) ? dailyAllowance(progress.remaining) : null
	);
	const spendingByCategory = $derived(
		new Map((spending?.categories ?? []).map((c) => [c.category, c.amount]))
	);

	let requestId = 0;

	async function load() {
		const current = ++requestId;
		loading = true;
		error = null;
		try {
			const [budgetList, result] = await Promise.all([
				api.listBudgets(key),
				api.spending(range.from, range.to)
			]);
			if (current !== requestId) return;
			budgets = budgetList;
			spending = result;
		} catch (e) {
			if (current === requestId) error = e instanceof Error ? e.message : String(e);
		} finally {
			if (current === requestId) loading = false;
		}
	}

	$effect(() => {
		void key;
		void range.from;
		void range.to;
		load();
	});
</script>

<div class="page-header">
	<h1>Dashboard</h1>
	<a class="button primary" href="/transactions/new">Add transaction</a>
</div>

<div class="card month">
	<button onclick={() => (month = shiftMonth(month, -1))} aria-label="Previous month">‹</button>
	<div>
		<strong>{monthLabel(month)}</strong>
		{#if !isCurrentMonth(month)}
			<button
				class="link"
				onclick={() => (month = new Date(now.getFullYear(), now.getMonth(), 1))}>Back to today</button
			>
		{/if}
	</div>
	<button onclick={() => (month = shiftMonth(month, 1))} aria-label="Next month">›</button>
</div>

{#if error}
	<p class="error" role="alert">{error} <button onclick={load}>Retry</button></p>
{/if}

{#if loading && spending === null}
	<p class="muted">Loading…</p>
{:else}
	<div class="cards">
		<section class="card">
			<h2>Spent</h2>
			<p class="kpi">{formatMoney(totalSpent, currency.symbol)}</p>
			<p class="muted">
				{progress.totalBudget > 0
					? `of ${formatMoney(progress.totalBudget, currency.symbol)} budgeted`
					: 'No budgets set yet'}
			</p>
		</section>
		<section class="card">
			<h2>Remaining</h2>
			<p class="kpi" class:over={progress.remaining < 0}>
				{formatMoney(progress.remaining, currency.symbol)}
			</p>
			<p class="muted">
				{#if allowance !== null && progress.totalBudget > 0}
					≈ {formatMoney(allowance, currency.symbol)} per day for the rest of the month
				{:else if progress.unbudgetedSpent > 0}
					{formatMoney(progress.unbudgetedSpent, currency.symbol)} spent outside budgets
				{:else}
					{totalSpent > 0 ? 'All spending is budgeted' : 'Nothing spent this month'}
				{/if}
			</p>
		</section>
	</div>

	{#if progress.totalBudget > 0}
		<div class="card overall">
			<div class="line">
				<strong>Budget progress</strong>
				<span class:over={progress.remaining < 0}>{Math.round(progress.ratio * 100)}%</span>
			</div>
			<div class="track">
				<div
					class="fill"
					class:full-fill={progress.remaining < 0}
					style:width={`${Math.min(progress.ratio, 1) * 100}%`}
				></div>
			</div>
			{#if progress.unbudgetedSpent > 0}
				<p class="muted unbudgeted">
					{formatMoney(progress.budgetedSpent, currency.symbol)} of {formatMoney(totalSpent, currency.symbol)}
					spent is covered by budgets ({formatMoney(progress.unbudgetedSpent, currency.symbol)} is not).
				</p>
			{/if}
		</div>
	{/if}

	<section class="card">
		<h2>Categories</h2>
		{#if budgets.length === 0}
			<p class="muted">
				Set per-category budgets to track them here. <a href="/budgets">Set budgets</a>
			</p>
		{:else}
			{#each budgets as budget (budget.categoryId)}
				<BudgetBar {budget} spent={spendingByCategory.get(budget.categoryId) ?? 0} symbol={currency.symbol} />
			{/each}
		{/if}
	</section>

	{#if spending && spending.categories.length > 0}
		<section class="card">
			<h2>Spending by category</h2>
			<ul class="breakdown">
				{#each spending.categories as c (c.category)}
					<li>
						<span>{c.name}</span>
						<span>{formatMoney(c.amount, currency.symbol)}</span>
					</li>
				{/each}
			</ul>
		</section>
	{/if}
{/if}

<style>
	.month {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		margin-bottom: 1rem;
	}

	.month button {
		font-size: 1.25rem;
		padding: 0.25rem 0.75rem;
	}

	.link {
		border: none;
		background: none;
		color: var(--primary-dark);
		padding: 0 0 0 0.5rem;
		font-size: 0.85rem;
	}

	.cards {
		display: grid;
		grid-template-columns: repeat(2, 1fr);
		gap: 1rem;
		margin-bottom: 1rem;
	}

	@media (max-width: 640px) {
		.cards {
			grid-template-columns: 1fr;
		}
	}

	h2 {
		margin: 0 0 0.5rem;
		font-size: 0.9rem;
		font-weight: 600;
		color: var(--muted);
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}

	.kpi {
		margin: 0;
		font-size: 1.8rem;
		font-weight: 700;
	}

	.kpi.over,
	.over {
		color: var(--danger);
	}

	.overall {
		margin-bottom: 1rem;
		display: grid;
		gap: 0.5rem;
	}

	.line {
		display: flex;
		justify-content: space-between;
	}

	.track {
		height: 10px;
		border-radius: 999px;
		background: color-mix(in srgb, var(--muted) 20%, transparent);
		overflow: hidden;
	}

	.fill {
		height: 100%;
		background: var(--primary);
	}

	.full-fill {
		background: var(--danger);
	}

	.breakdown {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.35rem;
	}

	.breakdown li {
		display: flex;
		justify-content: space-between;
	}

	.unbudgeted {
		margin: 0;
		font-size: 0.8rem;
	}
</style>
