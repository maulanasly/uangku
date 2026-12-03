<script lang="ts">
	import { api } from '#lib/api.js';
	import { currency } from '#lib/currency.svelte.js';
	import { isCurrentMonth, monthKey, monthLabel, shiftMonth } from '#lib/dates.js';
	import type { Budget, Category } from '#lib/types.js';

	const now = new Date();
	let month = $state(new Date(now.getFullYear(), now.getMonth(), 1));
	let categories = $state<Category[]>([]);
	let budgets = $state<Budget[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);
	let saving = $state<string | null>(null);

	/**
	 * Input values keyed by category id. `<input type="number">` coerces `bind:value`
	 * to a number (and to `null` when cleared), so drafts must be numeric.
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

<div class="page-header">
	<h1>Budgets</h1>
	<a href="/categories">Manage categories</a>
</div>

<div class="card month">
	<button onclick={() => (month = shiftMonth(month, -1))} aria-label="Previous month">‹</button>
	<div class="label">
		<strong>{monthLabel(month)}</strong>
		{#if !isCurrentMonth(month)}
			<button
				class="link"
				onclick={() => (month = new Date(now.getFullYear(), now.getMonth(), 1))}
			>
				Back to today
			</button>
		{/if}
	</div>
	<button onclick={() => (month = shiftMonth(month, 1))} aria-label="Next month">›</button>
</div>

<p class="muted">
	Monthly spending limit per category. A change applies from {monthLabel(month)} onward and leaves
	earlier months untouched. Leave a field empty to stop the budget from this month on.
</p>

{#if error}
	<p class="error" role="alert">{error} <button onclick={load}>Retry</button></p>
{/if}

{#if loading}
	<p class="muted">Loading…</p>
{:else}
	<ul class="list">
		{#each categories as category (category.id)}
			<li class="card row">
				<label for={`budget-${category.id}`}>{category.name}</label>
				<div class="control">
					<span class="symbol">{currency.symbol}</span>
					<input
						id={`budget-${category.id}`}
						type="number"
						inputmode="decimal"
						min="0"
						step="any"
						placeholder="No budget"
						bind:value={drafts[category.id]}
					/>
					<button
						class="primary"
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
	.month {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		margin-bottom: 0.75rem;
	}

	.month button {
		font-size: 1.25rem;
		padding: 0.25rem 0.75rem;
	}

	.label {
		display: flex;
		align-items: center;
	}

	.link {
		border: none;
		background: none;
		color: var(--primary-dark);
		padding: 0 0 0 0.5rem;
		font-size: 0.85rem;
	}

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

	input {
		width: 8rem;
	}

	label {
		font-weight: 600;
	}
</style>
