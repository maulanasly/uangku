<script lang="ts">
	import type { HTMLInputAttributes } from 'svelte/elements';
	import { currency } from '#lib/currency.svelte.js';
	import { caretAfterReformat, currencyFormat, reformatInput, toInputText } from '#lib/money.js';

	interface Props extends Omit<HTMLInputAttributes, 'value' | 'type' | 'oninput'> {
		/** The amount as a number, or null when the field is empty. */
		value: number | null;
		/** Called with the new amount on every edit, for parents that cannot bind. */
		onvalue?: (value: number | null) => void;
	}

	let { value = $bindable(), onvalue, ...rest }: Props = $props();

	const symbol = $derived(currency.symbol);
	const decimals = $derived(currencyFormat(symbol).decimals);
	let text = $state('');
	let focused = $state(false);

	// Show the stored value grouped, except while the user is typing in this field,
	// where the text they typed (already reformatted) is the source of truth.
	$effect(() => {
		const current = value;
		const sym = symbol;
		if (!focused) text = toInputText(current, sym);
	});

	function input(event: Event) {
		const field = event.currentTarget as HTMLInputElement;
		const before = field.value;
		const caret = field.selectionStart ?? before.length;
		const next = reformatInput(before, symbol);
		text = next.text;
		field.value = next.text;
		const at = caretAfterReformat(before, caret, next.text, symbol);
		field.setSelectionRange(at, at);
		value = next.value;
		onvalue?.(next.value);
	}
</script>

<input
	{...rest}
	type="text"
	inputmode={decimals === 0 ? 'numeric' : 'decimal'}
	autocomplete="off"
	value={text}
	oninput={input}
	onfocus={() => (focused = true)}
	onblur={() => {
		focused = false;
		text = toInputText(value, symbol);
	}}
/>
