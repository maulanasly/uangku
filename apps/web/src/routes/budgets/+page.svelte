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
	let incomeNames = $state<string[]>([]);
	let budgets = $state<Budget[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);
	let saving = $state(false);
	let saved = $state<string | null>(null);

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
			// Budgets cap spending; income categories have none.
			categories = cats.filter((c) => c.kind !== 'income');
			incomeNames = cats.filter((c) => c.kind === 'income').map((c) => c.name);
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

	/** Rows whose field differs from the budget in force: a new limit, or a cleared one. */
	const changes = $derived(
		categories.filter((c) => {
			const draft = drafts[c.id] ?? null;
			const current = budgetByCategory.get(c.id) ?? null;
			return draft !== current;
		})
	);

	async function saveAll(event: SubmitEvent) {
		event.preventDefault();
		if (changes.length === 0) return;
		saving = true;
		error = null;
		saved = null;
		const done: string[] = [];
		try {
			for (const category of changes) {
				const value = drafts[category.id] ?? null;
				if (value === null) await api.deleteBudget(category.id, key);
				else await api.setBudget(category.id, value, key);
				done.push(category.name);
			}
			saved = `Saved ${done.length === 1 ? done[0] : `${done.length} budgets`} from ${monthLabel(month)}.`;
		} catch (e) {
			const left = changes.length - done.length;
			error = `${message(e)}. ${done.length} saved, ${left} not saved; try again.`;
		} finally {
			saving = false;
			await load();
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
	{#if incomeNames.length > 0}
		Income categories ({incomeNames.join(', ')}) have no budget.
	{/if}
</p>

{#if error}
	<p class="error" role="alert">{error} <button onclick={load}>Try again</button></p>
{/if}

{#if loading}
	<p class="muted">Loading budgets for {monthLabel(month)}…</p>
{:else if categories.length === 0}
	<p class="muted">
		Budgets are set per spending category, and there are none yet.
		<a href="/categories">Add a category</a> first.
	</p>
{:else}
	<form onsubmit={saveAll}>
		<ul class="list">
			{#each categories as category (category.id)}
				<li class="card row" class:changed={changes.includes(category)}>
					<label for={`budget-${category.id}`}>{category.name}</label>
					<div class="control">
						<span class="symbol">{currency.symbol}</span>
						<MoneyInput
							id={`budget-${category.id}`}
							placeholder="No budget"
							bind:value={drafts[category.id]}
						/>
					</div>
				</li>
			{/each}
		</ul>
		<div class="actions">
			<button class="primary" type="submit" disabled={saving || changes.length === 0}>
				{saving
					? 'Saving…'
					: changes.length > 1
						? `Save ${changes.length} budgets`
						: 'Save budgets'}
			</button>
			<span class="muted" aria-live="polite">
				{saved ?? (changes.length === 0 ? 'No unsaved changes.' : '')}
			</span>
		</div>
	</form>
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

	.changed {
		border-color: var(--action);
	}

	.actions {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		flex-wrap: wrap;
		margin-top: 1rem;
	}

	/* The input lives inside MoneyInput, so the rule must reach past scoping. */
	.control :global(input) {
		width: 9rem;
	}

	label {
		font-weight: 600;
	}
</style>
