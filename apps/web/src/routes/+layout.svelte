<script lang="ts">
	import '../app.css';
	import favicon from '#lib/assets/favicon.svg';
	import { page } from '$app/state';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	const links = [
		{ href: '/dashboard', label: 'Dashboard' },
		{ href: '/transactions', label: 'Transactions' },
		{ href: '/analytics', label: 'Analytics' },
		{ href: '/budgets', label: 'Budgets' },
		{ href: '/settings', label: 'Settings' }
	];
</script>

<svelte:head>
	<link rel="icon" href={favicon} />
	<title>Uangku</title>
</svelte:head>

<div class="shell">
	<header>
		<a class="brand" href="/dashboard">Uangku</a>
		<nav aria-label="Main">
			{#each links as link (link.href)}
				<a
					href={link.href}
					aria-current={page.url.pathname.startsWith(link.href) ? 'page' : undefined}
				>
					{link.label}
				</a>
			{/each}
		</nav>
	</header>
	<main>
		{@render children()}
	</main>
</div>

<style>
	.shell {
		max-width: 960px;
		margin: 0 auto;
		padding: 0 1rem 3rem;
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
</style>
