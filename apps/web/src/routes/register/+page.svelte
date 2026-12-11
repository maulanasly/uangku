<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { keepDestination } from '#lib/after-signup.js';
	import { api, ApiError } from '#lib/api.js';
	import { auth } from '#lib/auth.svelte.js';
	import { currencyChoices } from '#lib/currency.svelte.js';
	import type { AuthConfig } from '#lib/types.js';

	const MIN_PASSWORD = 10;

	let email = $state('');
	let password = $state('');
	let confirm = $state('');
	let currency = $state('Rp');
	let submitting = $state(false);
	let error = $state<string | null>(null);

	// An invite link sends people here with `next=/join#<token>`.
	const invite = $derived(
		/^\/join#([0-9a-f]+)$/.exec(page.url.searchParams.get('next') ?? '')?.[1]
	);
	let config = $state<AuthConfig | null>(null);
	let unreachable = $state(false);
	let sentTo = $state<string | null>(null);

	$effect(() => {
		loadConfig();
	});

	async function loadConfig() {
		unreachable = false;
		try {
			config = await api.authConfig();
		} catch {
			unreachable = true;
		}
	}

	async function sendLink(event: SubmitEvent) {
		event.preventDefault();
		submitting = true;
		error = null;
		try {
			await api.signUp(email, invite);
			keepDestination(page.url.searchParams.get('next') || '/dashboard');
			sentTo = email.trim();
		} catch (e) {
			error =
				e instanceof ApiError && e.status === 429
					? 'Too many links asked for. Wait an hour, then try again.'
					: `Could not send the link: ${e instanceof Error ? e.message : String(e)}. Try again.`;
		} finally {
			submitting = false;
		}
	}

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
			await auth.register(email, password, currency, invite);
			await goto(page.url.searchParams.get('next') || '/dashboard', { replace: true });
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			submitting = false;
		}
	}
</script>

<svelte:head><title>Create account · Uangku</title></svelte:head>

<div class="card account">
	<h1>Create account</h1>
	{#if config === null}
		{#if unreachable}
			<p class="error" role="alert">
				Could not reach Uangku. <button onclick={loadConfig}>Try again</button>
			</p>
		{:else}
			<p class="muted">Loading…</p>
		{/if}
	{:else if !config.openRegistration && !invite}
		<p>
			Sign-ups are by invitation. Ask someone who uses this Uangku to send you a group invite link,
			then open it here.
		</p>
	{:else if sentTo}
		<p role="status">
			We sent a message to <strong>{sentTo}</strong>. Open the link in it to continue. It works for
			24 hours. Check your spam folder if it does not arrive.
		</p>
		<button onclick={() => (sentTo = null)}>Use a different email</button>
	{:else if config.sendsEmail}
		<form onsubmit={sendLink}>
			<label>
				Email
				<input type="email" autocomplete="email" bind:value={email} required />
			</label>
			{#if error}
				<p class="error" role="alert">{error}</p>
			{/if}
			<button class="primary" type="submit" disabled={submitting}>
				{submitting ? 'Sending…' : 'Send sign-up link'}
			</button>
		</form>
	{:else}
		<form onsubmit={submit}>
			<label>
				Email
				<input type="email" autocomplete="email" bind:value={email} required />
			</label>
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
				<span id="password-hint" class="hint muted">At least {MIN_PASSWORD} characters.</span>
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
	<p class="muted switch">Already have an account? <a href={`/login${page.url.search}`}>Sign in</a></p>
</div>

<style>
	strong {
		overflow-wrap: anywhere;
	}
</style>
