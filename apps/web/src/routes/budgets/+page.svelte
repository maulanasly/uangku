<script lang="ts">
	import { api } from '#lib/api.js';
	import { currency } from '#lib/currency.svelte.js';
	import MonthSwitcher from '#lib/components/MonthSwitcher.svelte';
	import MoneyInput from '#lib/components/MoneyInput.svelte';
	import { monthKey, monthLabel } from '#lib/dates.js';
	import type { Budget, Category } from '#lib/types.js';

	const now = new Date();
	let month = $state(new Date(now.getFullYear(), now.getMonth(), 1));
	let categories = $state<Category[]>([]);
	let budgets = $state<Budget[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);
	let saving = $state<string | null>(null);

	/**
	 * Input values keyed by category id. `MoneyInput` binds a number (or `null` when
	 * cleared), so drafts are numeric.
	 */
	let drafts = $state<Record<string, number | null>>({});

	const key = $derived(monthKey(month));
	const budgetByCategory = $derived(new Map(budgets.map((b) => [b.categoryId, b.monthlyLimit])));

	const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

	async function load() {
		loading = true;
		error = null;
		try {
			const [cats, list] = await Promise.all([api.listCategories(), api.listBudgets(key)]);
			categories = cats;
			budgets = list;
			drafts = Object.fromEntries(
				cats.map((c) => [c.id, list.find((b) => b.categoryId === c.id)?.monthlyLimit ?? null])
			);
		} catch (e) {
			error = message(e);
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		void key;
		load();
	});

	async function save(categoryId: string) {
		const value = drafts[categoryId];
		if (value === null || value === undefined) {
			await clear(categoryId);
			return;
		}
		if (!Number.isFinite(value) || value < 0) {
			error = 'Budgets must be non-negative numbers.';
			return;
		}
		saving = categoryId;
		error = null;
		try {
			await api.setBudget(categoryId, value, key);
			await load();
		} catch (e) {
			error = message(e);
		} finally {
			saving = null;
		}
	}

	async function clear(categoryId: string) {
		saving = categoryId;
		error = null;
		try {
			if (budgetByCategory.has(categoryId)) await api.deleteBudget(categoryId, key);
			await load();
		} catch (e) {
			error = message(e);
		} finally {
			saving = null;
		}
	}
</script>

<svelte:head><title>Budgets · Uangku</title></svelte:head>

<div class="page-header">
	<h1>Budgets</h1>
	<a href="/categories">Manage categories</a>
</div>

<MonthSwitcher bind:month />

<p class="muted">
	A limit you save applies from {monthLabel(month)} onward; earlier months keep theirs. Clear a
	field and save to stop that budget from {monthLabel(month)}.
</p>

{#if error}
	<p class="error" role="alert">{error} <button onclick={load}>Try again</button></p>
{/if}

{#if loading}
	<p class="muted">Loading budgets for {monthLabel(month)}…</p>
{:else if categories.length === 0}
	<p class="muted">
		Budgets are set per category, and there are none yet.
		<a href="/categories">Add a category</a> first.
	</p>
{:else}
	<ul class="list">
		{#each categories as category (category.id)}
			<li class="card row">
				<label for={`budget-${category.id}`}>{category.name}</label>
				<div class="control">
					<span class="symbol">{currency.symbol}</span>
					<MoneyInput
						id={`budget-${category.id}`}
						placeholder="No budget"
						bind:value={drafts[category.id]}
					/>
					<button
						class="primary"
						aria-label={`Save ${category.name} budget`}
						disabled={saving === category.id}
						onclick={() => save(category.id)}
					>
						{saving === category.id ? 'Saving…' : 'Save'}
					</button>
				</div>
			</li>
		{/each}
	</ul>
{/if}

<style>
	.list {
		list-style: none;
		padding: 0;
		margin: 1rem 0 0;
		display: grid;
		gap: 0.5rem;
	}

	.row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		flex-wrap: wrap;
	}

	.control {
		display: flex;
		align-items: center;
		gap: 0.4rem;
	}

	.symbol {
		color: var(--muted);
	}

	/* The input lives inside MoneyInput, so the rule must reach past scoping. */
	.control :global(input) {
		width: 9rem;
	}

	label {
		font-weight: 600;
	}
</style>
