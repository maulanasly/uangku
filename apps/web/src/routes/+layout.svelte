<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import '../app.css';
	import favicon from '#lib/assets/favicon.svg';
	import { auth } from '#lib/auth.svelte.js';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	const links = [
		{ href: '/dashboard', label: 'Dashboard' },
		{ href: '/transactions', label: 'Transactions' },
		{ href: '/analytics', label: 'Analytics' },
		{ href: '/budgets', label: 'Budgets' },
		{ href: '/settings', label: 'Settings' }
	];

	const path = $derived(page.url.pathname);
	const isPublic = $derived(path === '/login' || path === '/register');

	$effect(() => {
		void path;
		auth.ensure();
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
</script>

<svelte:head>
	<link rel="icon" href={favicon} />
	<title>Uangku</title>
</svelte:head>

{#if isPublic}
	<main class="standalone">
		{@render children()}
	</main>
{:else if auth.loading}
	<div class="shell"><p class="muted">Loading…</p></div>
{:else if auth.user === null}
	<div class="shell"><p class="muted">Redirecting to sign in…</p></div>
{:else}
	<div class="shell">
		<header>
			<a class="brand" href="/dashboard">Uangku</a>
			<nav aria-label="Main">
				{#each links as link (link.href)}
					<a
						href={link.href}
						aria-current={path.startsWith(link.href) ? 'page' : undefined}
					>
						{link.label}
					</a>
				{/each}
			</nav>
			<button class="account" onclick={() => goto('/settings')} title={auth.user.email}>
				{auth.user.email}
			</button>
		</header>
		<main>
			{@render children()}
		</main>
	</div>
{/if}

<style>
	.shell {
		max-width: 960px;
		margin: 0 auto;
		padding: 0 1rem 3rem;
	}

	.standalone {
		max-width: 420px;
		margin: 0 auto;
		padding: 4rem 1rem;
	}

	header {
		display: flex;
		align-items: center;
		gap: 1.5rem;
		padding: 1rem 0;
		flex-wrap: wrap;
	}

	.brand {
		font-weight: 700;
		font-size: 1.25rem;
		color: var(--primary);
		text-decoration: none;
	}

	nav {
		display: flex;
		gap: 0.25rem;
		flex-wrap: wrap;
	}

	nav a {
		padding: 0.4rem 0.75rem;
		border-radius: 999px;
		color: var(--muted);
		text-decoration: none;
	}

	nav a[aria-current='page'] {
		background: color-mix(in srgb, var(--primary) 15%, transparent);
		color: var(--primary-dark);
		font-weight: 600;
	}

	.account {
		margin-left: auto;
		font-size: 0.8rem;
		max-width: 16rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		color: var(--muted);
	}
</style>
