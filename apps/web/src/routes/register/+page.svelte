<script lang="ts">
	import { goto } from '$app/navigation';
	import { auth } from '#lib/auth.svelte.js';

	const MIN_PASSWORD = 10;

	let email = $state('');
	let password = $state('');
	let confirm = $state('');
	let submitting = $state(false);
	let error = $state<string | null>(null);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		error = null;
		if (password.length < MIN_PASSWORD) {
			error = `Use at least ${MIN_PASSWORD} characters.`;
			return;
		}
		if (password !== confirm) {
			error = 'The passwords do not match.';
			return;
		}
		submitting = true;
		try {
			await auth.register(email, password);
			await goto('/dashboard', { replace: true });
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			submitting = false;
		}
	}
</script>

<svelte:head><title>Create account · Uangku</title></svelte:head>

<div class="card">
	<h1>Create account</h1>
	<form onsubmit={submit}>
		<label>
			Email
			<input type="email" autocomplete="email" bind:value={email} required />
		</label>
		<label>
			Password
			<input
				type="password"
				autocomplete="new-password"
				minlength={MIN_PASSWORD}
				bind:value={password}
				required
			/>
			<span class="hint">At least {MIN_PASSWORD} characters.</span>
		</label>
		<label>
			Confirm password
			<input type="password" autocomplete="new-password" bind:value={confirm} required />
		</label>
		{#if error}
			<p class="error" role="alert">{error}</p>
		{/if}
		<button class="primary" type="submit" disabled={submitting}>
			{submitting ? 'Creating…' : 'Create account'}
		</button>
	</form>
	<p class="muted switch">Already have an account? <a href="/login">Sign in</a></p>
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

	.hint {
		font-size: 0.75rem;
	}

	.switch {
		margin: 1rem 0 0;
		font-size: 0.875rem;
	}
</style>
