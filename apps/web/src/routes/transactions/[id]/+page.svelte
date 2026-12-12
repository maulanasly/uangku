<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, ApiError } from '#lib/api.js';
	import TransactionForm from '#lib/components/TransactionForm.svelte';
	import type { Category, Transaction, TransactionInput } from '#lib/types.js';

	let categories = $state<Category[]>([]);
	let transaction = $state<Transaction | null>(null);
	let loading = $state(true);
	let submitting = $state(false);
	let error = $state<string | null>(null);
	/** Someone else saved or deleted it while this form was open. */
	let overtaken = $state<'changed' | 'deleted' | null>(null);

	const id = $derived(page.params.id ?? '');

	$effect(() => {
		const current = id;
		loading = true;
		Promise.all([api.listCategories(), api.getTransaction(current)])
			.then(([cats, tx]) => {
				categories = cats;
				transaction = tx;
			})
			.catch((e) => (error = e instanceof Error ? e.message : String(e)))
			.finally(() => (loading = false));
	});

	let deleting = $state(false);

	async function remove() {
		if (!transaction) return;
		const label = transaction.merchant || 'this transaction';
		if (!confirm(`Delete ${label}? This also deletes its items and cannot be undone.`)) return;
		deleting = true;
		error = null;
		try {
			await api.deleteTransaction(id);
			await goto('/transactions');
		} catch (e) {
			error = `Could not delete it: ${e instanceof Error ? e.message : String(e)}. Try again.`;
			deleting = false;
		}
	}

	async function showLatest() {
		error = null;
		try {
			transaction = await api.getTransaction(id);
			overtaken = null;
		} catch (e) {
			if (e instanceof ApiError && e.status === 404) overtaken = 'deleted';
			else error = `Could not load it: ${e instanceof Error ? e.message : String(e)}. Try again.`;
		}
	}

	async function save(input: TransactionInput) {
		submitting = true;
		error = null;
		try {
			await api.updateTransaction(id, { ...input, version: transaction?.version });
			await goto('/transactions');
		} catch (e) {
			if (e instanceof ApiError && e.code === 'stale') overtaken = 'changed';
			else if (e instanceof ApiError && e.status === 404) overtaken = 'deleted';
			else error = e instanceof Error ? e.message : String(e);
		} finally {
			submitting = false;
		}
	}
</script>

<svelte:head><title>Edit transaction · Uangku</title></svelte:head>

<div class="page-header">
	<h1>Edit transaction</h1>
	{#if transaction}
		<button class="danger" onclick={remove} disabled={deleting || submitting}>
			{deleting ? 'Deleting…' : 'Delete transaction'}
		</button>
	{/if}
</div>

{#if loading}
	<p class="muted">Loading the transaction…</p>
{:else if transaction}
	{#if overtaken === 'deleted'}
		<p class="error" role="alert">
			Someone else deleted this transaction. <a href="/transactions">Back to transactions</a>
		</p>
	{:else if overtaken === 'changed'}
		<p class="error" role="alert">
			Someone else changed this while you were editing it, so your changes are not saved.
			<button onclick={showLatest}>Show their version</button>
		</p>
	{/if}
	{#key `${transaction.id} ${transaction.version}`}
		<TransactionForm
			{categories}
			initial={transaction}
			{submitting}
			{error}
			onsubmit={save}
			oncancel={() => goto('/transactions')}
		/>
	{/key}
{:else}
	<p class="error" role="alert">
		Could not open this transaction: {error ?? 'it no longer exists'}.
	</p>
	<a href="/transactions">Back to transactions</a>
{/if}
