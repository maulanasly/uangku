<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import '../app.css';
	import { keepDestination } from '#lib/after-verify.js';
	import { auth } from '#lib/auth.svelte.js';
	import { spaces } from '#lib/spaces.svelte.js';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	// The Flutter app's five tabs. Budgets and categories are set up occasionally, so
	// they live under Settings (and the dashboard links to budgets) instead of the bar.
	const links = [
		{ href: '/dashboard', label: 'Dashboard', also: ['/scanner'] },
		{ href: '/transactions', label: 'Transactions', also: [] },
		{ href: '/analytics', label: 'Analytics', also: ['/prices'] },
		{ href: '/lists', label: 'Lists', also: [] },
		{ href: '/settings', label: 'Settings', also: ['/budgets', '/categories', '/groups', '/join'] }
	];
	const current = (link: (typeof links)[number]) =>
		[link.href, ...link.also].some((p) => path === p || path.startsWith(`${p}/`));

	const path = $derived(page.url.pathname);
	/** Pages for someone who is signed out, and only then. */
	const signsIn = $derived(path === '/login' || path === '/register');
	const isPublic = $derived(signsIn || path === '/forgot' || path === '/reset');
	const unconfirmed = $derived(auth.user?.needsVerification === true);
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
			const next = `${page.url.pathname}${page.url.search}${page.url.hash}`;
			goto(`/login?next=${encodeURIComponent(next)}`, { replace: true });
		}
	});

	$effect(() => {
		if (signsIn && auth.user !== null)
			goto(page.url.searchParams.get('next') || '/dashboard', { replace: true });
	});

	$effect(() => {
		if (!unconfirmed || isPublic || path === '/verify') return;
		keepDestination(`${page.url.pathname}${page.url.search}${page.url.hash}`);
		goto('/verify', { replace: true });
	});

	// Groups belong to the account: load them on sign-in, forget them on sign-out.
	const userId = $derived(auth.user && !unconfirmed ? auth.user.id : null);
	$effect(() => {
		const id = userId;
		const ready = !auth.loading;
		untrack(() => {
			if (id) spaces.load().catch(() => {});
			else if (ready) spaces.clear();
		});
	});

	function switchSpace(event: Event) {
		spaces.select((event.currentTarget as HTMLSelectElement).value || null);
		goto('/dashboard');
	}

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

{#if isPublic || (path === '/verify' && auth.user !== null)}
	<main class="standalone">
		<p class="product">
			<span class="brand">Uangku</span>
			<span class="muted">See where the month's money goes, from receipts to budgets.</span>
		</p>
		{@render children()}
	</main>
{:else if auth.loading}
	<div class="shell"><p class="muted">Checking your session…</p></div>
{:else if auth.user === null}
	<div class="shell"><p class="muted">Taking you to sign in…</p></div>
{:else if unconfirmed}
	<div class="shell"><p class="muted">Taking you to confirm your email…</p></div>
{:else if !spaces.loaded}
	<div class="shell"><p class="muted">Loading your records…</p></div>
{:else}
	<div class="shell">
		<header>
			<a class="brand" href="/dashboard">Uangku</a>
			{#if spaces.groups.length > 0}
				<select
					class="space"
					aria-label="Working in"
					value={spaces.currentId ?? ''}
					onchange={switchSpace}
				>
					<option value="">Personal</option>
					{#each spaces.groups as group (group.id)}
						<option value={group.id}>{group.name}</option>
					{/each}
				</select>
			{/if}
			<nav aria-label="Main">
				{#each links as link (link.href)}
					<a href={link.href} aria-current={current(link) ? 'page' : undefined}>
						{link.label}
					</a>
				{/each}
			</nav>
		</header>
		<main>
			<!-- A page belongs to one space: switching starts it afresh. -->
			{#key spaces.currentId}
				{@render children()}
			{/key}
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
		padding: 3rem 1rem;
	}

	.product {
		display: grid;
		gap: 0.15rem;
		margin: 0 0 1.25rem;
		text-align: center;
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

	.space {
		max-width: 12rem;
		font-weight: 600;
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

	/* Phones: the tabs become a bottom bar, in thumb reach and off the content's top. */
	@media (max-width: 640px) {
		.shell {
			padding-bottom: calc(5rem + env(safe-area-inset-bottom));
		}

		header {
			padding-bottom: 1rem;
		}

		nav {
			position: fixed;
			left: 0;
			right: 0;
			bottom: 0;
			z-index: 10;
			display: grid;
			grid-template-columns: repeat(5, minmax(0, 1fr));
			gap: 0;
			padding: 0.35rem 0.35rem calc(0.35rem + env(safe-area-inset-bottom));
			background: var(--surface);
			border-top: 1px solid var(--border);
		}

		/* Five equal tabs: labels stay on one line and shrink with very narrow screens. */
		nav a {
			justify-content: center;
			padding: 0;
			font-size: min(0.75rem, 3vw);
			white-space: nowrap;
		}
	}
</style>
