<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { ApiError } from '#lib/api.js';
	import { auth } from '#lib/auth.svelte.js';

	const MIN_PASSWORD = 10;

	const token = $derived(page.url.hash.slice(1));
	let password = $state('');
	let confirm = $state('');
	let submitting = $state(false);
	let expired = $state(false);
	let error = $state<string | null>(null);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		error = null;
		if (password !== confirm) {
			error = 'The passwords do not match.';
			return;
		}
		submitting = true;
		try {
			await auth.resetPassword(token, password);
			await goto('/dashboard', { replace: true });
		} catch (e) {
			if (e instanceof ApiError && e.status === 404) expired = true;
			else error = `Could not save it: ${e instanceof Error ? e.message : String(e)}. Try again.`;
		} finally {
			submitting = false;
		}
	}
</script>

<svelte:head>
	<title>New password · Uangku</title>
	<meta name="referrer" content="no-referrer" />
</svelte:head>

<div class="card account">
	<h1>Choose a new password</h1>
	{#if expired || !token}
		<p class="error" role="alert">
			This link was already used or is older than 1 hour. <a href="/forgot">Get a new link</a>
		</p>
	{:else}
		<form onsubmit={submit}>
			<div class="field">
				<label for="password">New password</label>
				<input
					id="password"
					type="password"
					autocomplete="new-password"
					minlength={MIN_PASSWORD}
					aria-describedby="password-hint"
					bind:value={password}
					required
				/>
				<span id="password-hint" class="hint muted">
					At least {MIN_PASSWORD} characters. Every other browser is signed out.
				</span>
			</div>
			<label>
				Confirm password
				<input type="password" autocomplete="new-password" bind:value={confirm} required />
			</label>
			{#if error}
				<p class="error" role="alert">{error}</p>
			{/if}
			<button class="primary" type="submit" disabled={submitting}>
				{submitting ? 'Saving…' : 'Save password'}
			</button>
		</form>
	{/if}
</div>
