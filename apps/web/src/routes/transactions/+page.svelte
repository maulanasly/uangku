<script lang="ts">
	import { api } from '#lib/api.js';
	import { formatDate, formatMoney } from '#lib/format.js';
	import type { Category, Transaction, TransactionQuery } from '#lib/types.js';

	let categories = $state<Category[]>([]);
	let transactions = $state<Transaction[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);

	let search = $state('');
	let category = $state('');
	let sort = $state<'date' | 'amount'>('date');
	let direction = $state<'asc' | 'desc'>('desc');

	const categoryNames = $derived(new Map(categories.map((c) => [c.id, c.name])));
	const total = $derived(transactions.reduce((sum, t) => sum + t.amount, 0));

	let requestId = 0;

	async function load() {
		const current = ++requestId;
		loading = true;
		error = null;
		const query: TransactionQuery = { search, category, sort, direction };
		try {
			const result = await api.listTransactions(query);
			if (current === requestId) transactions = result;
		} catch (e) {
			if (current === requestId) error = e instanceof Error ? e.message : String(e);
		} finally {
			if (current === requestId) loading = false;
		}
	}

	$effect(() => {
		api
			.listCategories()
			.then((result) => (categories = result))
			.catch((e) => (error = e instanceof Error ? e.message : String(e)));
	});

	$effect(() => {
		// Track every filter so the list reloads when any of them change.
		void [search, category, sort, direction];
		const timer = setTimeout(load, 200);
		return () => clearTimeout(timer);
	});

	async function remove(transaction: Transaction) {
		const label = transaction.merchant || 'this transaction';
		if (!confirm(`Delete ${label}? This also deletes its items.`)) return;
		try {
			await api.deleteTransaction(transaction.id);
			transactions = transactions.filter((t) => t.id !== transaction.id);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}
</script>

<div class="page-header">
	<h1>Transactions</h1>
	<a class="button primary" href="/transactions/new">Add transaction</a>
</div>

<div class="filters card">
	<input type="search" placeholder="Search merchant or note" bind:value={search} />
	<select bind:value={category} aria-label="Category">
		<option value="">All categories</option>
		{#each categories as c (c.id)}
			<option value={c.id}>{c.name}</option>
		{/each}
	</select>
	<select bind:value={sort} aria-label="Sort by">
		<option value="date">Date</option>
		<option value="amount">Amount</option>
	</select>
	<select bind:value={direction} aria-label="Direction">
		<option value="desc">Descending</option>
		<option value="asc">Ascending</option>
	</select>
</div>

{#if error}
	<p class="error" role="alert">{error} <button onclick={load}>Retry</button></p>
{/if}

{#if loading && transactions.length === 0}
	<p class="muted">Loading…</p>
{:else if transactions.length === 0 && !error}
	<div class="card empty">
		<p>No transactions found.</p>
		<a class="button primary" href="/transactions/new">Add your first transaction</a>
	</div>
{:else}
	<p class="muted summary" aria-live="polite">
		{transactions.length} shown · {formatMoney(total)} total
	</p>
	<ul class="list">
		{#each transactions as t (t.id)}
			<li class="card row">
				<a class="main" href={`/transactions/${encodeURIComponent(t.id)}`}>
					<span class="merchant">{t.merchant || 'Untitled'}</span>
					<span class="muted meta">
						{formatDate(t.date)} · {categoryNames.get(t.category) ?? t.category}
						{#if t.items.length > 0}· {t.items.length} item{t.items.length === 1 ? '' : 's'}{/if}
					</span>
				</a>
				<strong class="amount">{formatMoney(t.amount)}</strong>
				<button class="danger" onclick={() => remove(t)} aria-label={`Delete ${t.merchant}`}>
					Delete
				</button>
			</li>
		{/each}
	</ul>
{/if}

<style>
	.filters {
		display: grid;
		grid-template-columns: 2fr 1fr 1fr 1fr;
		gap: 0.5rem;
		margin-bottom: 1rem;
	}

	@media (max-width: 640px) {
		.filters {
			grid-template-columns: 1fr 1fr;
		}
		.filters input {
			grid-column: 1 / -1;
		}
	}

	.list {
		list-style: none;
		padding: 0;
		margin: 0;
		display: grid;
		gap: 0.5rem;
	}

	.row {
		display: flex;
		align-items: center;
		gap: 0.75rem;
	}

	.main {
		flex: 1;
		display: flex;
		flex-direction: column;
		text-decoration: none;
		color: inherit;
		min-width: 0;
	}

	.merchant {
		font-weight: 600;
	}

	.meta {
		font-size: 0.875rem;
	}

	.amount {
		white-space: nowrap;
	}

	.summary {
		margin: 0 0 0.5rem;
	}

	.empty {
		text-align: center;
	}
</style>
