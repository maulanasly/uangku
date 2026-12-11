<script lang="ts">
	import { goto } from '$app/navigation';
	import { api } from '#lib/api.js';
	import PhotoPicker from '#lib/components/PhotoPicker.svelte';
	import TransactionForm from '#lib/components/TransactionForm.svelte';
	import { currency } from '#lib/currency.svelte.js';
	import { formatExact } from '#lib/money.js';
	import { purchasedLines } from '#lib/shopping.js';
	import type {
		Category,
		ReceiptDraft,
		ReceiptItem,
		ReceiptParseResult,
		Transaction,
		TransactionInput
	} from '#lib/types.js';

	const MAX_MB = 8;

	let categories = $state<Category[]>([]);
	let categoriesError = $state<string | null>(null);
	let file = $state<File | null>(null);
	let previewUrl = $state<string | null>(null);
	let parsing = $state(false);
	let saving = $state(false);
	let error = $state<string | null>(null);
	let result = $state<ReceiptParseResult | null>(null);
	let rawOpen = $state(false);
	/** Only confirmed scans become training labels; unchecked by default on purpose. */
	let scanVerified = $state(false);

	const providerLabel = $derived(
		result === null
			? ''
			: result.provider === 'local'
				? 'Read on this server'
				: result.provider === 'llm'
					? 'Read by the configured vision model'
					: 'Read from a test fixture'
	);

	$effect(() => {
		api
			.listCategories()
			.then((list) => (categories = list))
			.catch((e) => (categoriesError = e instanceof Error ? e.message : String(e)));
	});

	// Free the object URL when it is replaced or the page unmounts.
	$effect(() => {
		const url = previewUrl;
		return () => {
			if (url) URL.revokeObjectURL(url);
		};
	});

	function choose(event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		const picked = input.files?.[0] ?? null;
		error = null;
		result = null;
		if (picked && picked.size > MAX_MB * 1024 * 1024) {
			error = `That image is larger than ${MAX_MB} MB. Take a smaller photo.`;
			file = null;
			previewUrl = null;
			return;
		}
		file = picked;
		previewUrl = picked ? URL.createObjectURL(picked) : null;
	}

	async function read() {
		if (!file) return;
		parsing = true;
		error = null;
		result = null;
		scanVerified = false;
		try {
			result = await api.parseReceipt(file);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			parsing = false;
		}
	}

	/** A discount row misread as larger than its line is ignored. */
	function discountOf(item: ReceiptItem): number {
		const discount = item.discountAmount ?? 0;
		return discount > 0 && discount <= item.total ? discount : 0;
	}

	/** Shapes a parsed receipt into the transaction form's initial state. */
	function toDraft(receipt: ReceiptDraft): Transaction {
		const category =
			categories.find((c) => c.id === 'cat_food')?.id ?? categories[0]?.id ?? '';
		const items = purchasedLines(receipt.items);
		const itemSum = items.reduce((sum, item) => sum + item.total - discountOf(item), 0);
		return {
			id: 'draft',
			date: receipt.date ?? new Date().toISOString(),
			amount: receipt.amount ?? itemSum,
			category,
			merchant: receipt.merchant ?? '',
			note: '',
			receiptImagePath: null,
			type: 'expense',
			addedBy: null,
			version: 1,
			items: items.map((item, index) => ({
				id: `draft-${index}`,
				transactionId: 'draft',
				name: item.name,
				quantity: item.quantity,
				unitPrice: item.unitPrice,
				weight: item.weight,
				total: item.total,
				discount: discountOf(item),
				position: index
			}))
		};
	}

	const cancelled = $derived(
		result ? result.receipt.items.length - purchasedLines(result.receipt.items).length : 0
	);
	const draft = $derived(result ? toDraft(result.receipt) : null);

	async function save(input: TransactionInput) {
		saving = true;
		error = null;
		try {
			const scanId = result?.scanId;
			await api.createTransaction(scanId ? { ...input, scanId, scanVerified } : input);
			await goto('/transactions');
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			saving = false;
		}
	}
</script>

<svelte:head><title>Scan receipt · Uangku</title></svelte:head>

<div class="page-header">
	<h1>Scan receipt</h1>
	<a href="/transactions/new">Enter it by hand instead</a>
</div>

{#if categoriesError}
	<p class="error" role="alert">Could not load your categories: {categoriesError}</p>
{/if}

<section class="card upload" aria-labelledby="upload-title">
	<h2 id="upload-title">Photo of the receipt</h2>
	<p class="muted">
		Fill the frame with the receipt, keep it flat, and avoid shadows. You check every field
		before anything is saved.
	</p>
	<PhotoPicker label="Take or choose a photo" fileName={file?.name} onchange={choose} />

	{#if previewUrl && !result}
		<img class="preview" src={previewUrl} alt="The receipt you chose" />
	{/if}

	<div class="actions">
		<button class="primary" onclick={read} disabled={!file || parsing}>
			{parsing ? 'Reading the receipt…' : 'Read receipt'}
		</button>
		{#if file}
			<span class="muted">{(file.size / 1024).toFixed(0)} KB</span>
		{/if}
	</div>
</section>

{#if error}
	<p class="error" role="alert">
		{error}
		{#if file}
			<button onclick={read}>Try again</button>
		{/if}
	</p>
{/if}

{#if result && draft}
	<!-- The photo stays in view beside the fields, so each value can be checked against it. -->
	<div class="review-layout">
		{#if previewUrl}
			<figure class="photo">
				<img src={previewUrl} alt="The receipt being checked" />
			</figure>
		{/if}
		<div class="review-main">
			<section class="card" aria-labelledby="review-title">
				<h2 id="review-title">Check what was read</h2>
				<p class="source muted">
					<span class="badge">{providerLabel}</span>
					{#if result.receipt.receiptId}· receipt {result.receipt.receiptId}{/if}
					{#if result.receipt.paymentMethod}· paid by {result.receipt.paymentMethod}{/if}
					{#if result.receipt.storeAddress}· {result.receipt.storeAddress}{/if}
				</p>

				{#if result.previousTransactionId}
					<p class="warning" role="status">
						You scanned this photo before.
						<a href={`/transactions/${encodeURIComponent(result.previousTransactionId)}`}
							>See the transaction it was saved as</a
						>.
					</p>
				{/if}
				{#if cancelled > 0}
					<p class="muted">Items cancelled on the receipt are left out below.</p>
				{/if}
				{#if result.receipt.reconciliationWarning}
					<p class="warning" role="status">{result.receipt.reconciliationWarning}</p>
				{/if}

				{#if result.receipt.items.length === 0}
					<p class="warning" role="status">
						No line items were found. Check the amount and add items by hand if you need them.
					</p>
				{/if}

				<dl class="summary money">
					<div><dt>Total</dt><dd>{formatExact(draft.amount, currency.symbol)}</dd></div>
					{#if result.receipt.subtotal != null}
						<div><dt>Subtotal</dt><dd>{formatExact(result.receipt.subtotal, currency.symbol)}</dd></div>
					{/if}
					{#if result.receipt.totalDiscount != null}
						<div>
							<dt>Discount</dt>
							<dd>{formatExact(result.receipt.totalDiscount, currency.symbol)}</dd>
						</div>
					{/if}
					{#if result.receipt.changeDue != null}
						<div><dt>Change</dt><dd>{formatExact(result.receipt.changeDue, currency.symbol)}</dd></div>
					{/if}
				</dl>

				{#if result.receipt.rawText}
					<details bind:open={rawOpen}>
						<summary>Text read from the image</summary>
						<pre>{result.receipt.rawText}</pre>
					</details>
				{/if}
			</section>

			{#key result}
				<TransactionForm
					{categories}
					initial={draft}
					deriveAmountFromItems={false}
					submitting={saving}
					{error}
					onsubmit={save}
					oncancel={() => goto('/transactions')}
				>
					{#snippet beforeActions()}
						{#if result?.scanId}
							<label class="verify">
								<input type="checkbox" bind:checked={scanVerified} />
								<span>
									These values match the receipt
									<span class="muted">
										This scan is kept on the server as training data. Tick this after fixing the
										fields so it can be used as a correct example.
									</span>
								</span>
							</label>
						{/if}
					{/snippet}
				</TransactionForm>
			{/key}
		</div>
	</div>
{/if}

<style>
	.review-layout {
		display: grid;
		gap: 1rem;
	}

	.review-main {
		display: grid;
		gap: 1rem;
		min-width: 0;
	}

	.photo {
		margin: 0;
	}

	.photo img {
		display: block;
		width: 100%;
		max-height: 50vh;
		object-fit: contain;
		border: 1px solid var(--border);
		border-radius: var(--radius-card);
		background: var(--surface-alt);
	}

	@media (min-width: 900px) {
		.review-layout {
			grid-template-columns: minmax(0, 2fr) minmax(0, 3fr);
			align-items: start;
		}

		.photo {
			position: sticky;
			top: 1rem;
		}

		.photo img {
			max-height: calc(100vh - 2rem);
		}
	}

	.upload {
		display: grid;
		gap: 0.75rem;
		margin-bottom: 1rem;
	}

	.upload h2 {
		margin: 0;
	}


	.preview {
		max-width: min(100%, 360px);
		max-height: 360px;
		object-fit: contain;
		border: 1px solid var(--border);
		border-radius: var(--radius-input);
		background: var(--surface-alt);
	}

	.actions {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		flex-wrap: wrap;
	}

	.source {
		margin: 0 0 0.75rem;
		font-size: 0.9rem;
	}

	.badge {
		display: inline-block;
		padding: 0.15rem 0.5rem;
		border-radius: var(--radius-chip);
		background: var(--selected);
		color: var(--text);
		font-size: 0.8rem;
	}

	.warning {
		margin: 0 0 0.75rem;
		padding: 0.6rem 0.8rem;
		border: 1px solid var(--pace);
		border-radius: var(--radius-input);
		background: var(--surface);
	}

	.summary {
		display: flex;
		flex-wrap: wrap;
		gap: 1.5rem;
		margin: 0 0 0.75rem;
	}

	.summary dt {
		font-size: 0.8rem;
		color: var(--muted);
	}

	.summary dd {
		margin: 0;
		font-weight: 600;
	}

	details {
		margin-bottom: 0.75rem;
	}

	summary {
		cursor: pointer;
		min-height: 44px;
		display: flex;
		align-items: center;
	}

	.verify {
		display: flex;
		align-items: flex-start;
		gap: 0.6rem;
		min-height: 44px;
		font-weight: 600;
	}

	.verify input {
		width: 1.25rem;
		height: 1.25rem;
		margin-top: 0.1rem;
		flex: none;
	}

	.verify .muted {
		display: block;
		font-weight: 400;
		font-size: 0.85rem;
	}

	pre {
		overflow-x: auto;
		background: var(--surface-alt);
		padding: 0.75rem;
		border-radius: var(--radius-input);
		font-size: 0.8rem;
		line-height: 1.5;
	}
</style>
