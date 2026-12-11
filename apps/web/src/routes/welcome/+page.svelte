<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { takeDestination } from '#lib/after-signup.js';
	import { ApiError } from '#lib/api.js';
	import { auth } from '#lib/auth.svelte.js';
	import { currencyChoices } from '#lib/currency.svelte.js';

	const MIN_PASSWORD = 10;

	const token = $derived(page.url.hash.slice(1));
	let password = $state('');
	let confirm = $state('');
	let currency = $state('Rp');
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
			await auth.finishSignUp(token, password, currency);
			await goto(takeDestination() || '/dashboard', { replace: true });
		} catch (e) {
			if (e instanceof ApiError && e.status === 404) expired = true;
			else error = `Could not create your account: ${e instanceof Error ? e.message : String(e)}. Try again.`;
		} finally {
			submitting = false;
		}
	}
</script>

<svelte:head>
	<title>Finish signing up · Uangku</title>
	<meta name="referrer" content="no-referrer" />
</svelte:head>

<div class="card account">
	<h1>Finish signing up</h1>
	{#if expired || !token}
		<p class="error" role="alert">
			This link was already used or is older than 24 hours. <a href="/register">Get a new link</a> or
			<a href="/login">sign in</a>
		</p>
	{:else}
		<form onsubmit={submit}>
			<div class="field">
				<label for="password">Password</label>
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
					At least {MIN_PASSWORD} characters.
				</span>
			</div>
			<label>
				Confirm password
				<input type="password" autocomplete="new-password" bind:value={confirm} required />
			</label>
			<div class="field">
				<label for="currency">Currency</label>
				<select id="currency" bind:value={currency} aria-describedby="currency-hint">
					{#each currencyChoices as choice (choice.symbol)}
						<option value={choice.symbol}>{choice.symbol} · {choice.name}</option>
					{/each}
				</select>
				<span id="currency-hint" class="hint muted">You can change it later in Settings.</span>
			</div>
			{#if error}
				<p class="error" role="alert">{error}</p>
			{/if}
			<button class="primary" type="submit" disabled={submitting}>
				{submitting ? 'Creating…' : 'Create account'}
			</button>
		</form>
	{/if}
</div>
