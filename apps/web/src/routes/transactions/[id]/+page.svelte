<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api } from '#lib/api.js';
	import TransactionForm from '#lib/components/TransactionForm.svelte';
	import type { Category, Transaction, TransactionInput } from '#lib/types.js';

	let categories = $state<Category[]>([]);
	let transaction = $state<Transaction | null>(null);
	let loading = $state(true);
	let submitting = $state(false);
	let error = $state<string | null>(null);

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

	async function save(input: TransactionInput) {
		submitting = true;
		error = null;
		try {
			await api.updateTransaction(id, input);
			await goto('/transactions');
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			submitting = false;
		}
	}
</script>

<svelte:head><title>Edit transaction · Uangku</title></svelte:head>

<div class="page-header">
	<h1>Edit transaction</h1>
</div>

{#if loading}
	<p class="muted">Loading the transaction…</p>
{:else if transaction}
	{#key transaction.id}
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
