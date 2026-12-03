<script lang="ts">
	import { goto } from '$app/navigation';
	import { api } from '#lib/api.js';
	import TransactionForm from '#lib/components/TransactionForm.svelte';
	import type { Category, TransactionInput } from '#lib/types.js';

	let categories = $state<Category[]>([]);
	let loading = $state(true);
	let submitting = $state(false);
	let error = $state<string | null>(null);

	$effect(() => {
		api
			.listCategories()
			.then((result) => (categories = result))
			.catch((e) => (error = e instanceof Error ? e.message : String(e)))
			.finally(() => (loading = false));
	});

	async function save(input: TransactionInput) {
		submitting = true;
		error = null;
		try {
			await api.createTransaction(input);
			await goto('/transactions');
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			submitting = false;
		}
	}
</script>

<div class="page-header">
	<h1>Add transaction</h1>
</div>

{#if loading}
	<p class="muted">Loading…</p>
{:else}
	<TransactionForm
		{categories}
		{submitting}
		{error}
		onsubmit={save}
		oncancel={() => goto('/transactions')}
	/>
{/if}
