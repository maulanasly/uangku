<script lang="ts">
	import { api } from '#lib/api.js';
	import { budgetProgress } from '#lib/budget.js';
	import { currency } from '#lib/currency.svelte.js';
	import MonthSwitcher from '#lib/components/MonthSwitcher.svelte';
	import SpendBar from '#lib/components/SpendBar.svelte';
	import {
		dailyAllowance,
		daysLeftInMonth,
		isCurrentMonth,
		monthKey,
		monthLabel,
		monthPace,
		monthRange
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
	const current = $derived(isCurrentMonth(month));
	const pace = $derived(monthPace(month));
	const totalSpent = $derived(spending?.total ?? 0);
	const received = $derived(spending?.received ?? 0);
	// Progress counts only categories that have a budget for this month.
	const progress = $derived(budgetProgress(spending?.categories ?? [], budgets));
	const spentByCategory = $derived(
		new Map((spending?.categories ?? []).map((c) => [c.category, c.amount]))
	);
	const budgeted = $derived(new Set(budgets.map((b) => b.categoryId)));
	const unbudgeted = $derived((spending?.categories ?? []).filter((c) => !budgeted.has(c.category)));

	let requestId = 0;

	async function load() {
		const id = ++requestId;
		loading = true;
		error = null;
		try {
			const [budgetList, result] = await Promise.all([
				api.listBudgets(key),
				api.spending(range.from, range.to)
			]);
			if (id !== requestId) return;
			budgets = budgetList;
			spending = result;
		} catch (e) {
			if (id === requestId) error = e instanceof Error ? e.message : String(e);
		} finally {
			if (id === requestId) loading = false;
		}
	}

	$effect(() => {
		void key;
		void range.from;
		load();
	});
</script>

<svelte:head><title>Dashboard · Uangku</title></svelte:head>

<div class="page-header">
	<h1>Dashboard</h1>
	<div class="header-actions">
		<a class="button" href="/scanner">Scan receipt</a>
		<a class="button primary" href="/transactions/new">Add transaction</a>
	</div>
</div>

<MonthSwitcher bind:month />

{#if error}
	<p class="error" role="alert">
		Could not load {monthLabel(month)}: {error}
		<button onclick={load}>Try again</button>
	</p>
{/if}

{#if loading && spending === null}
	<p class="muted">Loading {monthLabel(month)}…</p>
{:else if spending}
	<section class="card focus" aria-labelledby="focus-label">
		{#if progress.totalBudget > 0}
			<p id="focus-label" class="muted">
				{progress.remaining < 0 ? 'Over budget' : 'Left to spend'}
			</p>
			<p class="figure money" class:over={progress.remaining < 0}>
				{formatMoney(Math.abs(progress.remaining), currency.symbol)}
			</p>
			<p class="muted money">
				{#if current && progress.remaining > 0}
					About {formatMoney(dailyAllowance(progress.remaining), currency.symbol)} a day for the
					next {daysLeftInMonth()} days.
				{:else}
					{formatMoney(totalSpent, currency.symbol)} spent in {monthLabel(month)}.
				{/if}
			</p>
			<SpendBar
				label="All budgets"
				spent={progress.budgetedSpent}
				limit={progress.totalBudget}
				symbol={currency.symbol}
				{pace}
				size="large"
			/>
			{#if pace !== null}
				<p class="legend muted">
					<span class="tick" aria-hidden="true"></span>
					Pace: where spending would be today if spread evenly across the month.
				</p>
			{/if}
		{:else}
			<p id="focus-label" class="muted">Spent in {monthLabel(month)}</p>
			<p class="figure money">{formatMoney(totalSpent, currency.symbol)}</p>
			<p class="muted">
				No budgets apply to this month.
				<a href="/budgets">Set budgets</a> to see what is left to spend.
			</p>
		{/if}
	</section>

	{#if received > 0}
		<!-- Secondary to "left to spend": money in, money out, and what remains. -->
		<section class="card flow" aria-labelledby="flow-title">
			<h2 id="flow-title">Money in and out</h2>
			<dl class="money">
				<div><dt>Received</dt><dd>{formatMoney(received, currency.symbol)}</dd></div>
				<div><dt>Spent</dt><dd>{formatMoney(totalSpent, currency.symbol)}</dd></div>
				<div>
					<dt>{received >= totalSpent ? 'Kept' : 'Spent beyond income'}</dt>
					<dd class:over={received < totalSpent}>
						{formatMoney(Math.abs(received - totalSpent), currency.symbol)}
					</dd>
				</div>
			</dl>
		</section>
	{/if}

	{#if budgets.length > 0}
		<section class="card stack" aria-labelledby="by-budget">
			<h2 id="by-budget">By budget</h2>
			{#each budgets as budget (budget.categoryId)}
				<SpendBar
					label={budget.categoryName}
					spent={spentByCategory.get(budget.categoryId) ?? 0}
					limit={budget.monthlyLimit}
					symbol={currency.symbol}
					{pace}
				/>
			{/each}
		</section>
	{/if}

	{#if unbudgeted.length > 0}
		<section class="card" aria-labelledby="no-budget">
			<h2 id="no-budget">Spent without a budget</h2>
			<ul class="plain">
				{#each unbudgeted as c (c.category)}
					<li>
						<span>{c.name}</span>
						<span class="money">{formatMoney(c.amount, currency.symbol)}</span>
					</li>
				{/each}
			</ul>
		</section>
	{/if}

	{#if totalSpent === 0 && budgets.length === 0 && received === 0}
		<p class="muted">
			Nothing recorded for {monthLabel(month)}.
			<a href="/transactions/new">Add a transaction</a> to start tracking it.
		</p>
	{/if}
{/if}

<style>
	.header-actions {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
	}

	.flow {
		margin-bottom: 1rem;
	}

	.flow dl {
		display: flex;
		flex-wrap: wrap;
		gap: 1.5rem;
		margin: 0;
	}

	.flow dt {
		font-size: 0.8rem;
		color: var(--muted);
	}

	.flow dd {
		margin: 0;
		font-weight: 600;
		font-size: 1.1rem;
	}

	.flow dd.over {
		color: var(--danger);
	}

	.focus {
		display: grid;
		gap: 0.5rem;
		margin-bottom: 1rem;
		padding: 1.5rem;
	}

	.focus p {
		margin: 0;
	}

	.figure {
		font-size: 2.5rem;
		font-weight: 700;
		line-height: 1.1;
	}

	.figure.over {
		color: var(--danger);
	}

	.legend {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		font-size: 0.85rem;
	}

	.tick {
		width: 3px;
		height: 14px;
		border-radius: 2px;
		background: var(--pace);
		flex: none;
	}

	.stack {
		display: grid;
		gap: 1.25rem;
		margin-bottom: 1rem;
	}

	.stack h2 {
		margin: 0;
	}

	.plain {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.4rem;
	}

	.plain li {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
	}
</style>
