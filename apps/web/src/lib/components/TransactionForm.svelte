<script lang="ts">
	import { amountNote, followsItemsInitially } from '#lib/amount.js';
	import { untrack } from 'svelte';
	import { api } from '#lib/api.js';
	import { spaces } from '#lib/spaces.svelte.js';
	import { currency } from '#lib/currency.svelte.js';
	import { formatDate, fromDateInput, toDateInput } from '#lib/format.js';
	import { formatExact } from '#lib/money.js';
	import MoneyInput from './MoneyInput.svelte';
	import type { Snippet } from 'svelte';
	import type { Category, Transaction, TransactionInput } from '#lib/types.js';

	interface Props {
		categories: Category[];
		initial?: Transaction;
		submitting?: boolean;
		error?: string | null;
		/**
		 * Whether the amount may start out following the item sum. It does for new
		 * entries and for saved ones whose amount equals their items; a scanned
		 * receipt passes false so its printed total wins. Typing an amount always
		 * stops it following.
		 */
		deriveAmountFromItems?: boolean;
		onsubmit: (input: TransactionInput) => void;
		oncancel: () => void;
		/** Extra fields shown just above the save button, e.g. the scanner's training checkbox. */
		beforeActions?: Snippet;
	}

	let {
		categories,
		initial,
		submitting = false,
		error = null,
		deriveAmountFromItems = true,
		onsubmit,
		oncancel,
		beforeActions
	}: Props = $props();

	/** `<input type="number">` binds numbers (null when empty), never strings. */
	interface ItemDraft {
		key: number;
		name: string;
		quantity: number | null;
		unitPrice: number | null;
		total: number | null;
		discount: number | null;
	}

	let nextKey = 0;
	const toDraft = (
		item?: Partial<{ name: string; quantity: number; unitPrice: number | null; total: number; discount: number }>
	): ItemDraft => ({
		key: nextKey++,
		name: item?.name ?? '',
		quantity: item?.quantity ?? 1,
		unitPrice: item?.unitPrice ?? null,
		total: item?.total ?? null,
		discount: item?.discount || null
	});

	// The parent keys this form per transaction, so reading `initial` once is intended.
	/* svelte-ignore state_referenced_locally */
	let date = $state(toDateInput(initial?.date ?? new Date().toISOString()));
	/* svelte-ignore state_referenced_locally */
	let category = $state(initial?.category ?? '');
	/* svelte-ignore state_referenced_locally */
	let merchant = $state(initial?.merchant ?? '');
	/* svelte-ignore state_referenced_locally */
	let note = $state(initial?.note ?? '');
	/* svelte-ignore state_referenced_locally */
	let manualAmount = $state<number | null>(initial?.amount ?? null);
	/* svelte-ignore state_referenced_locally */
	let items = $state<ItemDraft[]>((initial?.items ?? []).map(toDraft));
	/* svelte-ignore state_referenced_locally */
	let showDiscounts = $state((initial?.items ?? []).some((i) => i.discount > 0));
	let localError = $state<string | null>(null);

	const groups = $derived([
		{ label: 'Spending', items: categories.filter((c) => c.kind !== 'income') },
		{ label: 'Income', items: categories.filter((c) => c.kind === 'income') }
	]);
	// The API derives the type from the category; sending it keeps the two in step.
	const isIncome = $derived(categories.find((c) => c.id === category)?.kind === 'income');

	const round = (value: number) => Math.round(value * 100) / 100;
	const itemsTotal = $derived(round(items.reduce((sum, i) => sum + (i.total ?? 0) - (i.discount ?? 0), 0)));
	// Like the Flutter app, a new entry's amount is the sum of its items. A saved or
	// scanned total that differs (discount, tax, unlisted items) is kept, never
	// silently replaced by the item sum.
	/* svelte-ignore state_referenced_locally */
	let following = $state(
		followsItemsInitially(
			deriveAmountFromItems,
			initial?.amount,
			round((initial?.items ?? []).reduce((sum, i) => sum + i.total - i.discount, 0)),
			initial?.items.length ?? 0
		)
	);
	const amount = $derived(following && items.length > 0 ? itemsTotal : manualAmount);
	const note_ = $derived(
		amountNote(amount, itemsTotal, items.length, following, (v) => formatExact(v, currency.symbol))
	);

	function typeAmount(value: number | null) {
		following = false;
		manualAmount = value;
	}

	function useItemSum() {
		following = true;
		manualAmount = itemsTotal;
	}

	function updateTotal(item: ItemDraft) {
		if (item.unitPrice !== null && item.quantity !== null) {
			item.total = round(item.quantity * item.unitPrice);
		}
	}

	// A new entry is checked against what is already saved, so a receipt scanned or
	// typed twice is not counted twice. It only ever warns.
	/* svelte-ignore state_referenced_locally */
	const isNew = !initial || initial.id === 'draft';
	let form: HTMLFormElement;
	let similar = $state<Transaction[]>([]);
	let checking = $state(false);
	let accepted = '';
	const entry = $derived(`${date}|${amount}`);

	/** Whether to hold a save: a likely copy exists, or the entry changed meanwhile. */
	async function findSimilar() {
		const asked = entry;
		if (!isNew || !amount || asked === accepted) return false;
		let found: Transaction[] = [];
		try {
			found = await api.similarTransactions(fromDateInput(date), amount);
		} catch {
			// The check is a courtesy; failing it must not stop a save.
		}
		if (asked !== entry) return true;
		similar = found;
		return found.length > 0;
	}

	function saveAnyway() {
		accepted = entry;
		similar = [];
		form.requestSubmit();
	}

	$effect(() => {
		// An answer about one date and amount says nothing about another.
		void entry;
		untrack(() => (similar = []));
	});

	$effect(() => {
		// A scanned draft arrives complete, so say so before it is checked line by line.
		if (initial) untrack(() => void findSimilar());
	});

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (checking) return;
		localError = null;

		if (!category) {
			localError = 'Choose a category.';
			return;
		}
		for (const [index, item] of items.entries()) {
			const which = item.name.trim() || `Item ${index + 1}`;
			if (!item.name.trim()) {
				localError = `Item ${index + 1} needs a name.`;
				return;
			}
			if (item.quantity === null || item.quantity <= 0) {
				localError = `${which} needs a quantity above zero.`;
				return;
			}
			if (item.total === null || item.total < 0) {
				localError = `${which} needs a total of zero or more.`;
				return;
			}
			if ((item.discount ?? 0) > item.total) {
				localError = `The discount on ${which} is more than its total.`;
				return;
			}
		}
		if (amount === null || !Number.isFinite(amount) || amount < 0) {
			localError = 'Enter an amount of zero or more, or add items.';
			return;
		}

		checking = true;
		const blocked = await findSimilar();
		checking = false;
		if (blocked) return;

		onsubmit({
			date: fromDateInput(date),
			amount,
			category,
			type: isIncome ? 'income' : 'expense',
			merchant: merchant.trim(),
			note: note.trim(),
			items: items.map((i) => ({
				name: i.name.trim(),
				quantity: i.quantity ?? 1,
				unitPrice: i.unitPrice,
				total: i.total ?? 0,
				discount: i.discount ?? 0
			}))
		});
	}
</script>

<form class="card" onsubmit={submit} bind:this={form}>
	<div class="grid">
		<label>
			Category
			<select bind:value={category} required>
				<option value="" disabled>Choose a category</option>
				{#each categories as c (c.id)}
					<option value={c.id}>{c.name}</option>
				{/each}
			</select>
		</label>
		<label>
			Date
			<input type="date" bind:value={date} required />
		</label>
		<label>
			Merchant
			<input bind:value={merchant} placeholder="e.g. Indomaret" />
		</label>
		<div class="amount">
			<label>
				Amount ({currency.symbol})
				<MoneyInput
					value={amount}
					onvalue={typeAmount}
					aria-describedby="amount-note"
					required
				/>
			</label>
			{#if note_.kind !== 'none'}
				<p id="amount-note" class="note" class:differs={note_.kind === 'differs'}>
					{note_.text}
					{#if note_.kind === 'differs'}
						<button type="button" class="link" onclick={useItemSum}>Use the item sum</button>
					{/if}
				</p>
			{/if}
		</div>
	</div>

	<label>
		Note
		<textarea rows="2" bind:value={note}></textarea>
	</label>

	<fieldset>
		<legend>Items (optional)</legend>
		{#each items as item, index (item.key)}
			<div class="item" class:discounted={showDiscounts}>
				<label class="name">
					Item {index + 1}
					<input bind:value={item.name} placeholder="e.g. Milk 1L" />
				</label>
				<label>
					Qty
					<input
						type="number"
						step="any"
						min="0"
						bind:value={item.quantity}
						oninput={() => updateTotal(item)}
					/>
				</label>
				<label>
					Unit price
					<MoneyInput bind:value={item.unitPrice} onvalue={() => updateTotal(item)} />
				</label>
				<label>
					Total
					<MoneyInput bind:value={item.total} />
				</label>
				{#if showDiscounts}
					<label>
						Discount
						<MoneyInput bind:value={item.discount} />
					</label>
				{/if}
				<button
					type="button"
					class="remove"
					aria-label={`Remove item ${index + 1}`}
					onclick={() => (items = items.filter((i) => i.key !== item.key))}
				>
					Remove
				</button>
			</div>
		{/each}
		<div class="adders">
			<button type="button" onclick={() => (items = [...items, toDraft()])}>Add item</button>
			{#if items.length > 0 && !showDiscounts}
				<button type="button" onclick={() => (showDiscounts = true)}>Add discounts</button>
			{/if}
		</div>
	</fieldset>

	{#if localError || error}
		<p class="error" role="alert">{localError ?? error}</p>
	{/if}

	{@render beforeActions?.()}

	{#if similar.length > 0}
		<div class="similar" role="alert">
			<p><strong>You may already have this one.</strong> Same amount on the same day:</p>
			<ul>
				{#each similar as t (t.id)}
					<li>
						<a href={`/transactions/${encodeURIComponent(t.id)}`}>{t.merchant || 'No merchant'}</a>,
						<span class="money">{formatExact(t.amount, currency.symbol)}</span>, {formatDate(t.date)}
					</li>
				{/each}
			</ul>
			<button type="button" onclick={saveAnyway} disabled={submitting}>It is different, save it</button>
		</div>
	{/if}

	<div class="actions">
		<button type="button" onclick={oncancel} disabled={submitting}>Cancel</button>
		<button type="submit" class="primary" disabled={submitting || checking}>
			{submitting ? 'Saving…' : spaces.group ? `Save to ${spaces.group.name}` : 'Save transaction'}
		</button>
	</div>
</form>

<style>
	/* Breakpoints follow the form's own width, so it adapts beside the scanner photo too. */
	form {
		display: grid;
		gap: 1rem;
		container-type: inline-size;
	}

	.grid {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.75rem;
	}

	@container (max-width: 560px) {
		.grid {
			grid-template-columns: 1fr;
		}
	}

	label,
	.amount {
		display: grid;
		gap: 0.25rem;
		align-content: start;
	}

	.note {
		margin: 0;
		font-size: 0.85rem;
		color: var(--muted);
	}

	/* A total that differs from its items is worth reading, so it uses body text. */
	.note.differs {
		color: var(--text);
	}

	.link {
		display: inline;
		min-height: 0;
		padding: 0;
		border: 0;
		background: none;
		color: var(--action);
		text-decoration: underline;
		font: inherit;
	}

	.link:hover:not(:disabled) {
		background: none;
	}

	fieldset {
		border: 1px solid var(--border);
		border-radius: var(--radius-input);
		display: grid;
		gap: 0.75rem;
		margin: 0;
		min-width: 0;
	}

	legend {
		font-weight: 600;
		padding: 0 0.25rem;
	}

	.item {
		display: grid;
		grid-template-columns: 3fr 1fr 1.3fr 1.3fr auto;
		gap: 0.5rem;
		align-items: end;
	}

	.item.discounted {
		grid-template-columns: 3fr 1fr 1.3fr 1.3fr 1.3fr auto;
	}

	.adders {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.similar {
		padding: 0.75rem 1rem;
		border: 1px solid var(--action);
		border-radius: var(--radius-input);
	}

	.similar p {
		margin: 0;
	}

	.similar ul {
		margin: 0.35rem 0 0.6rem;
		padding-left: 1.25rem;
	}

	@container (max-width: 560px) {
		.item,
		.item.discounted {
			grid-template-columns: repeat(3, minmax(0, 1fr));
			padding-bottom: 0.75rem;
			border-bottom: 1px solid var(--border);
		}

		.item .name,
		.item .remove {
			grid-column: 1 / -1;
		}
	}


	.actions {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
		justify-content: flex-end;
	}
</style>
