<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { auth } from '#lib/auth.svelte.js';

	let email = $state('');
	let password = $state('');
	let submitting = $state(false);
	let error = $state<string | null>(null);

	const nextPath = $derived(page.url.searchParams.get('next') || '/dashboard');

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		submitting = true;
		error = null;
		try {
			await auth.login(email, password);
			await goto(nextPath, { replace: true });
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			submitting = false;
		}
	}
</script>

<svelte:head><title>Sign in · Uangku</title></svelte:head>

<div class="card">
	<h1>Sign in</h1>
	<form onsubmit={submit}>
		<label>
			Email
			<input type="email" autocomplete="email" bind:value={email} required />
		</label>
		<label>
			Password
			<input type="password" autocomplete="current-password" bind:value={password} required />
		</label>
		{#if error}
			<p class="error" role="alert">{error}</p>
		{/if}
		<button class="primary" type="submit" disabled={submitting}>
			{submitting ? 'Signing in…' : 'Sign in'}
		</button>
	</form>
	<p class="muted switch">No account? <a href={`/register${page.url.search}`}>Create one</a></p>
</div>

<style>
	h1 {
		margin: 0 0 1rem;
	}

	form {
		display: grid;
		gap: 0.75rem;
	}

	label {
		display: grid;
		gap: 0.25rem;
		font-size: 0.875rem;
		color: var(--muted);
	}

	label :global(input) {
		color: var(--text);
	}

	.switch {
		margin: 1rem 0 0;
		font-size: 0.875rem;
	}
</style>
