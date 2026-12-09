<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import '../app.css';
	import { auth } from '#lib/auth.svelte.js';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	const links = [
		{ href: '/dashboard', label: 'Dashboard' },
		{ href: '/transactions', label: 'Transactions' },
		{ href: '/analytics', label: 'Analytics' },
		{ href: '/lists', label: 'Lists' },
		{ href: '/budgets', label: 'Budgets' },
		{ href: '/settings', label: 'Settings' }
	];

	const path = $derived(page.url.pathname);
	const isPublic = $derived(path === '/login' || path === '/register');
	let signingOut = $state(false);

	$effect(() => {
		void path;
		auth.ensure();
	});

	$effect(() => {
		const theme = auth.user?.theme ?? 'system';
		if (theme === 'system') delete document.documentElement.dataset.theme;
		else document.documentElement.dataset.theme = theme;
	});

	$effect(() => {
		if (!isPublic && !auth.loading && auth.user === null) {
			const next = `${page.url.pathname}${page.url.search}`;
			goto(`/login?next=${encodeURIComponent(next)}`, { replace: true });
		}
	});

	$effect(() => {
		if (isPublic && auth.user !== null) goto('/dashboard', { replace: true });
	});

	async function signOut() {
		signingOut = true;
		try {
			await auth.logout();
			await goto('/login', { replace: true });
		} finally {
			signingOut = false;
		}
	}
</script>

{#if isPublic}
	<main class="standalone">
		{@render children()}
	</main>
{:else if auth.loading}
	<div class="shell"><p class="muted">Checking your session…</p></div>
{:else if auth.user === null}
	<div class="shell"><p class="muted">Taking you to sign in…</p></div>
{:else}
	<div class="shell">
		<header>
			<a class="brand" href="/dashboard">Uangku</a>
			<nav aria-label="Main">
				{#each links as link (link.href)}
					<a href={link.href} aria-current={path.startsWith(link.href) ? 'page' : undefined}>
						{link.label}
					</a>
				{/each}
			</nav>
		</header>
		<main>
			{@render children()}
		</main>
		<footer>
			<span class="muted">Signed in as {auth.user.email}</span>
			<button onclick={signOut} disabled={signingOut}>
				{signingOut ? 'Signing out…' : 'Sign out'}
			</button>
		</footer>
	</div>
{/if}

<style>
	.shell {
		max-width: 960px;
		margin: 0 auto;
		padding: 0 1rem 2rem;
	}

	.standalone {
		max-width: 420px;
		margin: 0 auto;
		padding: 4rem 1rem;
	}

	header {
		display: flex;
		align-items: center;
		gap: 1.25rem;
		padding: 1rem 0 1.5rem;
		flex-wrap: wrap;
	}

	.brand {
		font-weight: 700;
		font-size: 1.25rem;
		color: var(--text);
		text-decoration: none;
	}

	nav {
		display: flex;
		gap: 0.25rem;
		flex-wrap: wrap;
	}

	nav a {
		display: inline-flex;
		align-items: center;
		min-height: 44px;
		padding: 0 0.85rem;
		border-radius: var(--radius-chip);
		color: var(--muted);
		text-decoration: none;
	}

	nav a:hover {
		background: var(--surface-alt);
		color: var(--text);
	}

	nav a[aria-current='page'] {
		background: var(--selected);
		color: var(--text);
		font-weight: 600;
	}

	footer {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		flex-wrap: wrap;
		margin-top: 3rem;
		padding-top: 1rem;
		border-top: 1px solid var(--border);
		font-size: 0.875rem;
	}

	@media (max-width: 640px) {
		header {
			gap: 0.5rem;
		}

		nav {
			width: 100%;
		}
	}
</style>
