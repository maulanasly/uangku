<script lang="ts">
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { ApiError } from '#lib/api.js';
	import { auth } from '#lib/auth.svelte.js';

	const token = $derived(page.url.hash.slice(1));
	let status = $state<'checking' | 'done' | 'expired' | 'failed'>('checking');
	let error = $state('');

	$effect(() => {
		const current = token;
		untrack(() => confirm(current));
	});

	async function confirm(current: string) {
		status = 'checking';
		try {
			await auth.confirmEmail(current);
			status = 'done';
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
			status = e instanceof ApiError && e.status === 404 ? 'expired' : 'failed';
		}
	}
</script>

<svelte:head><title>Confirm your new email · Uangku</title></svelte:head>

<div class="page-header">
	<h1>Confirm your new email</h1>
</div>

{#if status === 'checking'}
	<p class="muted">Confirming your new email…</p>
{:else if status === 'done'}
	<p role="status">Done. From now on, sign in with <strong>{auth.user?.email}</strong>.</p>
	<p><a href="/dashboard">Go to your dashboard</a></p>
{:else if status === 'expired'}
	<p class="error" role="alert">
		This link was already used, is older than 24 hours, or is for a different account than
		{auth.user?.email}. <a href="/settings">Ask for a new one in Settings</a>
	</p>
{:else}
	<p class="error" role="alert">
		Could not change your email: {error}.
		<button onclick={() => confirm(token)}>Try again</button>
	</p>
{/if}

<style>
	strong,
	.error {
		overflow-wrap: anywhere;
	}
</style>
