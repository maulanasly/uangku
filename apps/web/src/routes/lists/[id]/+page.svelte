<script lang="ts">
	import { tick } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, ApiError } from '#lib/api.js';
	import MoneyInput from '#lib/components/MoneyInput.svelte';
	import PhotoPicker from '#lib/components/PhotoPicker.svelte';
	import TransactionForm from '#lib/components/TransactionForm.svelte';
	import { spaces } from '#lib/spaces.svelte.js';
	import { currency } from '#lib/currency.svelte.js';
	import { formatDate, formatMoney } from '#lib/format.js';
	import { formatExact } from '#lib/money.js';
	import { describeLine, expenseDraft, itemsFromScan, sumTotals } from '#lib/shopping.js';
	import type {
		Category,
		ShoppingItemPatch,
		ShoppingList,
		ShoppingListItem,
		Transaction,
		TransactionInput
	} from '#lib/types.js';

	const MAX_MB = 8;
	const id = $derived(page.params.id ?? '');

	let list = $state<ShoppingList | null>(null);
	let categories = $state<Category[]>([]);
	let loading = $state(true);
	let loadError = $state<string | null>(null);
	let error = $state<string | null>(null);
	let notice = $state<string | null>(null);
	let busy = $state(false);

	// New item form. Number inputs bind numbers, or null when cleared.
	let newName = $state('');
	let newQuantity = $state<number | null>(1);
	let newPrice = $state<number | null>(null);

	// Inline edit of one item.
	let editing = $state<string | null>(null);
	let before: Pick<ShoppingListItem, 'name' | 'quantity' | 'unitPrice'>;
	let editName = $state('');
	let editQuantity = $state<number | null>(1);
	let editPrice = $state<number | null>(null);

	let renaming = $state(false);
	let renameValue = $state('');

	let photo = $state<File | null>(null);
	let scanning = $state(false);

	let checkout = $state<Transaction | null>(null);
	let saving = $state(false);
	let checkoutError = $state<string | null>(null);

	const checked = $derived(list?.items.filter((i) => i.checked) ?? []);
	// While the expense form is open the list is frozen, so the items being bought
	// cannot change underneath it.
	const locked = $derived(busy || checkout !== null);
	const checkedTotal = $derived(sumTotals(checked));
	/** Exact amounts for lines and the expense; rounded only for the list's estimate. */
	const money = (amount: number) => formatExact(amount, currency.symbol);
	const roughly = (amount: number) => formatMoney(amount, currency.symbol);
	const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

	async function load(current: string) {
		loading = true;
		loadError = null;
		try {
			const [found, cats] = await Promise.all([
				api.getShoppingList(current),
				api.listCategories()
			]);
			list = found;
			categories = cats;
		} catch (e) {
			loadError = message(e);
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		load(id);
	});

	// In a group, others tick items too: look for their changes every few seconds. Any
	// write of ours in the meantime is newer than the answer, so the answer is dropped.
	let writes = 0;
	$effect(() => {
		if (!spaces.group) return;
		const current = id;
		const timer = setInterval(async () => {
			if (document.hidden || busy || editing !== null || checkout !== null) return;
			const before = writes;
			try {
				const fresh = await api.getShoppingList(current);
				if (before === writes && !busy && editing === null && checkout === null) list = fresh;
			} catch (e) {
				// Otherwise the next look may work; a real problem shows on the next change.
				if (gone(e)) loadError = 'someone deleted it';
			}
		}, 4000);
		return () => clearInterval(timer);
	});

	const gone = (e: unknown) => e instanceof ApiError && e.status === 404;

	/** After a write that someone else's change got in the way of: shows where things are. */
	async function catchUp() {
		try {
			list = await api.getShoppingList(id);
			editing = null;
			error = 'Someone else changed that a moment ago. This is the list as it is now.';
		} catch (e) {
			if (gone(e)) loadError = 'someone deleted it';
			else error = message(e);
		}
	}

	/** Runs a write that returns the updated list, reporting failures in place. */
	async function apply(write: () => Promise<ShoppingList>, done?: string) {
		writes++;
		busy = true;
		error = null;
		notice = null;
		try {
			list = await write();
			if (done) notice = done;
			return true;
		} catch (e) {
			if (gone(e)) await catchUp();
			else error = message(e);
			return false;
		} finally {
			busy = false;
		}
	}

	async function addItem(event: SubmitEvent) {
		event.preventDefault();
		const name = newName.trim();
		if (!name) {
			error = 'Type the item name, then add it.';
			return;
		}
		if (newQuantity !== null && newQuantity <= 0) {
			error = 'Quantity must be more than zero.';
			return;
		}
		const ok = await apply(() =>
			api.addShoppingItems(id, [{ name, quantity: newQuantity ?? 1, unitPrice: newPrice }])
		);
		if (ok) {
			newName = '';
			newQuantity = 1;
			newPrice = null;
			document.getElementById('item-name')?.focus();
		}
	}

	async function toggle(item: ShoppingListItem) {
		const next = !item.checked;
		// Tick immediately; the server's copy replaces it, or the tick reverts on failure.
		item.checked = next;
		const ok = await apply(() => api.updateShoppingItem(id, item.id, { checked: next }));
		if (!ok) item.checked = !next;
	}

	function startEdit(item: ShoppingListItem) {
		editing = item.id;
		before = { name: item.name, quantity: item.quantity, unitPrice: item.unitPrice };
		editName = item.name;
		editQuantity = item.quantity;
		editPrice = item.unitPrice;
		error = null;
	}

	async function saveEdit(event: SubmitEvent, item: ShoppingListItem) {
		event.preventDefault();
		const name = editName.trim();
		if (!name) {
			error = 'An item needs a name. Type one or delete the item.';
			return;
		}
		if (editQuantity === null || editQuantity <= 0) {
			error = 'Quantity must be more than zero.';
			return;
		}
		// Only what changed here, so a change someone else made meanwhile is kept.
		const patch: ShoppingItemPatch = {};
		if (name !== before.name) patch.name = name;
		if (editQuantity !== before.quantity) patch.quantity = editQuantity;
		if (editPrice !== before.unitPrice) patch.unitPrice = editPrice;
		const ok = await apply(() => api.updateShoppingItem(id, item.id, patch));
		if (ok) editing = null;
	}

	async function removeItem(item: ShoppingListItem) {
		await apply(() => api.deleteShoppingItem(id, item.id));
	}

	function choosePhoto(event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		const picked = input.files?.[0] ?? null;
		error = null;
		if (picked && picked.size > MAX_MB * 1024 * 1024) {
			error = `That photo is larger than ${MAX_MB} MB. Take a smaller one.`;
			photo = null;
			input.value = '';
			return;
		}
		photo = picked;
	}

	async function readPhoto() {
		if (!photo) return;
		scanning = true;
		error = null;
		notice = null;
		try {
			const result = await api.parseReceipt(photo, 'list');
			const items = itemsFromScan(result.receipt.items);
			if (items.length === 0) {
				notice =
					'No items were found in that photo. Add them by hand, or try a flatter, brighter photo.';
				return;
			}
			const added = items.length === 1 ? '1 item' : `${items.length} items`;
			await apply(() => api.addShoppingItems(id, items), `Added ${added} from the photo.`);
		} catch (e) {
			error = message(e);
		} finally {
			scanning = false;
		}
	}

	async function rename(event: SubmitEvent) {
		event.preventDefault();
		const name = renameValue.trim();
		if (!name) {
			error = 'A list needs a name.';
			return;
		}
		if (await apply(() => api.updateShoppingList(id, { name }))) renaming = false;
	}

	async function setCompleted(completed: boolean) {
		await apply(
			() => api.updateShoppingList(id, { completed }),
			completed ? 'Marked as done.' : 'Reopened.'
		);
	}

	async function removeList() {
		if (!list) return;
		if (!confirm(`Delete "${list.name}" and all its items? This cannot be undone.`)) return;
		busy = true;
		try {
			await api.deleteShoppingList(id);
			await goto('/lists');
		} catch (e) {
			error = message(e);
			busy = false;
		}
	}

	async function startCheckout() {
		checkout = expenseDraft(
			checked,
			categories.filter((c) => c.kind !== 'income').map((c) => c.id)
		);
		checkoutError = null;
		notice = null;
		await tick();
		document.getElementById('checkout-title')?.scrollIntoView({ block: 'start' });
	}

	async function saveExpense(input: TransactionInput) {
		saving = true;
		checkoutError = null;
		try {
			const ids = checked.map((i) => i.id);
			const result = await api.checkoutShoppingList(id, ids, input);
			list = result.list;
			checkout = null;
			const count = ids.length === 1 ? '1 item' : `${ids.length} items`;
			notice = result.list.completed
				? `Expense saved and ${count} removed. Everything on this list is bought, so it is marked as done.`
				: `Expense saved and ${count} removed from the list.`;
		} catch (e) {
			if (e instanceof ApiError && (e.status === 409 || e.status === 404)) {
				// Something being bought is gone, perhaps bought by someone else.
				checkout = null;
				await catchUp();
			} else checkoutError = message(e);
		} finally {
			saving = false;
		}
	}
</script>

<svelte:head><title>{list ? `${list.name} · Shopping lists` : 'Shopping list'} · Uangku</title></svelte:head>

{#if loading}
	<div class="page-header"><h1>Shopping list</h1></div>
	<p class="muted">Loading the list…</p>
{:else if loadError || !list}
	<div class="page-header"><h1>Shopping list</h1></div>
	<p class="error" role="alert">
		Could not open this list: {loadError ?? 'it was not found'}.
		<a href="/lists">Back to your lists</a>
	</p>
{:else}
	<div class="page-header">
		{#if renaming}
			<form class="rename" onsubmit={rename}>
				<label class="visually-hidden" for="rename">List name</label>
				<input id="rename" maxlength="200" bind:value={renameValue} />
				<button class="primary" type="submit" disabled={busy}>Save name</button>
				<button type="button" onclick={() => (renaming = false)}>Cancel</button>
			</form>
		{:else}
			<h1 class:done={list.completed}>{list.name}</h1>
		{/if}
		<div class="header-actions">
			{#if !renaming}
				<button
					onclick={() => {
						renameValue = list?.name ?? '';
						renaming = true;
					}}
				>
					Rename
				</button>
			{/if}
			<button onclick={() => setCompleted(!list?.completed)} disabled={busy}>
				{list.completed ? 'Reopen list' : 'Mark as done'}
			</button>
			<button class="danger" onclick={removeList} disabled={busy}>Delete list</button>
		</div>
	</div>

	<p class="muted status money" aria-live="polite">
		<a href="/lists">All lists</a> · {formatDate(list.date)}
		· {`${list.checkedCount} of ${list.itemCount} checked`}
		· estimated {roughly(list.estimatedTotal)}
	</p>

	{#if error}
		<p class="error" role="alert">{error}</p>
	{/if}
	{#if notice}
		<p class="notice" role="status">
			{notice}
			{#if notice.startsWith('Expense saved')}<a href="/transactions">See it in transactions</a>{/if}
		</p>
	{/if}

	<form class="card add" onsubmit={addItem}>
		<h2>Add an item</h2>
		<div class="fields">
			<label class="name-field">
				Item
				<input id="item-name" maxlength="200" autocomplete="off" bind:value={newName} />
			</label>
			<label>
				Quantity
				<input type="number" inputmode="decimal" min="0" step="any" bind:value={newQuantity} />
			</label>
			<label>
				Unit price ({currency.symbol})
				<MoneyInput placeholder="Optional" bind:value={newPrice} />
			</label>
			<button class="primary" type="submit" disabled={locked}>Add to list</button>
		</div>
		<div class="photo">
			<p class="muted photo-hint">Or add items from a photo of a written list or a receipt.</p>
			<PhotoPicker label="Choose a photo" fileName={photo?.name} onchange={choosePhoto} />
			<button type="button" onclick={readPhoto} disabled={!photo || scanning || locked}>
				{scanning ? 'Reading the photo…' : 'Add items from photo'}
			</button>
		</div>
	</form>

	{#if list.items.length === 0}
		<p class="muted">No items yet. Add them above, one at a time or from a photo.</p>
	{:else}
		<ul class="items">
			{#each list.items as item (item.id)}
				<li class="card item" class:checked={item.checked}>
					{#if editing === item.id}
						<form class="edit" onsubmit={(e) => saveEdit(e, item)}>
							<label class="name-field">
								Item
								<input maxlength="200" bind:value={editName} />
							</label>
							<label>
								Quantity
								<input type="number" inputmode="decimal" min="0" step="any" bind:value={editQuantity} />
							</label>
							<label>
								Unit price ({currency.symbol})
								<MoneyInput placeholder="Optional" bind:value={editPrice} />
							</label>
							<div class="edit-actions">
								<button class="primary" type="submit" disabled={busy}>Save item</button>
								<button type="button" onclick={() => (editing = null)}>Cancel</button>
							</div>
						</form>
					{:else}
						<label class="tick">
							<input
								type="checkbox"
								checked={item.checked}
								disabled={locked}
								onchange={() => toggle(item)}
							/>
							<span class="text">
								<span class="item-name">{item.name}</span>
								<span class="muted line money">{describeLine(item, money)}</span>
							</span>
						</label>
						<div class="item-actions">
							<button
								onclick={() => startEdit(item)}
								disabled={locked}
								aria-label={`Edit ${item.name}`}
							>
								Edit
							</button>
							<button
								onclick={() => removeItem(item)}
								disabled={locked}
								aria-label={`Delete ${item.name}`}
							>
								Delete
							</button>
						</div>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}

	{#if checked.length > 0 && !checkout}
		<div class="checkout-bar">
			<button class="primary" onclick={startCheckout} disabled={busy}>
				Create expense ({checked.length} · {money(checkedTotal)})
			</button>
			<span class="muted">Saves the ticked items as one expense and removes them from the list.</span>
		</div>
	{/if}

	{#if checkout}
		<section aria-labelledby="checkout-title" class="checkout">
			<h2 id="checkout-title">Check the expense</h2>
			<p class="muted">
				Add the shop and adjust the amount to match what you paid. Saving removes the ticked
				items from this list; the list is locked until you save or cancel.
			</p>
			{#key checkout}
				<TransactionForm
					{categories}
					initial={checkout}
					submitting={saving}
					error={checkoutError}
					onsubmit={saveExpense}
					oncancel={() => (checkout = null)}
				/>
			{/key}
		</section>
	{/if}
{/if}

<style>
	h1.done {
		text-decoration: line-through;
		color: var(--muted);
	}

	h1 {
		overflow-wrap: anywhere;
	}

	.header-actions,
	.rename {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
	}

	.rename input {
		flex: 1;
		min-width: 12rem;
	}

	.status {
		margin: -0.5rem 0 1rem;
	}

	.notice {
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: var(--radius-input);
		padding: 0.6rem 0.8rem;
	}

	.add {
		display: grid;
		gap: 0.75rem;
		margin-bottom: 1rem;
	}

	.add h2 {
		margin: 0;
	}

	.fields,
	.edit {
		display: grid;
		grid-template-columns: 2fr 1fr 1fr auto;
		gap: 0.5rem;
		align-items: end;
	}

	.fields label,
	.edit label {
		display: grid;
		gap: 0.25rem;
		font-size: 0.875rem;
		color: var(--muted);
	}

	.photo {
		display: flex;
		gap: 0.5rem;
		align-items: end;
		flex-wrap: wrap;
		border-top: 1px solid var(--border);
		padding-top: 0.75rem;
	}

	.photo-hint {
		margin: 0;
		font-size: 0.875rem;
		flex-basis: 100%;
	}

	.items {
		list-style: none;
		padding: 0;
		margin: 0 0 1rem;
		display: grid;
		gap: 0.5rem;
	}

	.item {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.5rem 0.75rem;
	}

	.item.checked {
		border-color: var(--action);
	}

	.tick {
		flex: 1;
		display: flex;
		align-items: center;
		gap: 0.75rem;
		min-height: 44px;
		cursor: pointer;
		min-width: 0;
	}

	.tick input {
		width: 1.25rem;
		height: 1.25rem;
		min-height: 0;
		flex: none;
		cursor: pointer;
	}

	.text {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}

	.item-name {
		overflow-wrap: anywhere;
	}

	.checked .item-name {
		text-decoration: line-through;
		color: var(--muted);
	}

	.line {
		font-size: 0.85rem;
	}

	.item-actions,
	.edit-actions {
		display: flex;
		gap: 0.5rem;
	}

	.edit {
		flex: 1;
	}

	.checkout-bar {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		flex-wrap: wrap;
		margin-bottom: 1rem;
	}

	.checkout h2 {
		margin-bottom: 0.25rem;
	}

	@media (max-width: 640px) {
		.fields,
		.edit {
			grid-template-columns: 1fr 1fr;
		}
		.name-field,
		.fields > button,
		.edit-actions {
			grid-column: 1 / -1;
		}
		.photo {
			flex-direction: column;
			align-items: stretch;
		}
		.item {
			flex-wrap: wrap;
		}
		/* Names get the full width; Edit and Delete drop below, right-aligned. */
		.tick {
			flex-basis: 100%;
		}
		.item-actions {
			margin-left: auto;
		}
	}
</style>
