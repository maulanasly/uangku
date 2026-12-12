<script lang="ts">
	import { api, ApiError } from '#lib/api.js';

	let email = $state('');
	let sentTo = $state<string | null>(null);
	let sendsEmail = $state(true);
	let submitting = $state(false);
	let error = $state<string | null>(null);

	$effect(() => {
		// If this fails the form still works; the server has the last word.
		api.authConfig().then((c) => (sendsEmail = c.sendsEmail)).catch(() => {});
	});

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		submitting = true;
		error = null;
		try {
			await api.forgotPassword(email);
			sentTo = email.trim();
		} catch (e) {
			error =
				e instanceof ApiError && e.status === 429
					? 'Too many reset requests. Wait an hour, then try again.'
					: `Could not send the link: ${e instanceof Error ? e.message : String(e)}. Try again.`;
		} finally {
			submitting = false;
		}
	}
</script>

<svelte:head><title>Reset password · Uangku</title></svelte:head>

<div class="card account">
	<h1>Reset password</h1>
	{#if !sendsEmail}
		<p>This Uangku does not send email. Ask the person who runs it to set a new password for you.</p>
	{:else if sentTo}
		<p role="status">
			If {sentTo} has an account, a link to choose a new password is on its way. It works for 1
			hour. Check your spam folder if it does not arrive.
		</p>
	{:else}
		<form onsubmit={submit}>
			<label>
				Email
				<input type="email" autocomplete="email" bind:value={email} required />
			</label>
			{#if error}
				<p class="error" role="alert">{error}</p>
			{/if}
			<button class="primary" type="submit" disabled={submitting}>
				{submitting ? 'Sending…' : 'Send reset link'}
			</button>
		</form>
	{/if}
	<p class="muted switch"><a href="/login">Back to sign in</a></p>
</div>
