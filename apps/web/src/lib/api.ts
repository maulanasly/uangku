import { spaceId } from './space-id.js';
import type {
	AuthConfig,
	SignedIn,
	InvitePreview,
	Space,
	SpaceDetail,
	Budget,
	CategoryTopItems,
	PriceHistory,
	PriceSummary,
	PriceTrends,
	ProductSuggestion,
	CheckoutResult,
	ShoppingItemInput,
	ShoppingItemPatch,
	ShoppingList,
	ShoppingListSummary,
	ReceiptParseResult,
	Category,
	CategoryKind,
	Spending,
	Transaction,
	TransactionInput,
	TransactionPatch,
	TransactionQuery,
	TransactionSummary,
	User
} from './types.js';

export class ApiError extends Error {
	constructor(
		readonly status: number,
		readonly code: string,
		message: string
	) {
		super(message);
		this.name = 'ApiError';
	}
}

type Fetch = typeof fetch;

export function buildQuery(params: Record<string, string | number | undefined | null>): string {
	const search = new URLSearchParams();
	for (const [key, value] of Object.entries(params)) {
		if (value === undefined || value === null || value === '') continue;
		search.set(key, String(value));
	}
	const text = search.toString();
	return text ? `?${text}` : '';
}

/** `space` names the group a request is about; null is the personal space. */
export function createApi(
	fetchFn: Fetch = fetch,
	base = '',
	space: () => string | null = () => null
) {
	const inSpace = (): Record<string, string> => {
		const id = space();
		return id ? { 'x-space-id': id } : {};
	};

	// Proof that a change comes from this page, and whose session it belongs to.
	let csrf: string | null = null;
	let account: string | null = null;

	function remember({ csrfToken, ...user }: SignedIn): User {
		csrf = csrfToken;
		account = user.id;
		return user;
	}

	async function send<T>(
		method: string,
		path: string,
		headers: Record<string, string>,
		body: BodyInit | undefined,
		retry = true
	): Promise<T> {
		const response = await fetchFn(`${base}${path}`, {
			method,
			credentials: 'include',
			headers: {
				...inSpace(),
				...headers,
				...(csrf === null || method === 'GET' ? {} : { 'x-csrf-token': csrf })
			},
			body
		});

		if (response.status === 204) return undefined as T;

		const text = await response.text();
		const data = text ? JSON.parse(text) : null;
		if (!response.ok) {
			const error = data?.error;
			if (error?.code === 'csrf' && retry) {
				// Another tab started a new session. Carry on if it is the same person, but
				// never write into the account of someone else.
				const before = account;
				const now = await send<SignedIn>('GET', '/api/auth/me', {}, undefined, false);
				if (before !== null && now.id !== before) {
					throw new ApiError(
						response.status,
						'other_account',
						'Another account signed in from a different tab. Reload this page'
					);
				}
				remember(now);
				return send<T>(method, path, headers, body, false);
			}
			throw new ApiError(
				response.status,
				error?.code ?? 'unknown',
				error?.message ?? `Request failed (${response.status})`
			);
		}
		return data as T;
	}

	function request<T>(method: string, path: string, body?: unknown): Promise<T> {
		return body === undefined
			? send<T>(method, path, {}, undefined)
			: send<T>(method, path, { 'content-type': 'application/json' }, JSON.stringify(body));
	}

	const signedIn = async (answer: Promise<SignedIn>) => remember(await answer);

	return {
		me: () => signedIn(request('GET', '/api/auth/me')),
		authConfig: () => request<AuthConfig>('GET', '/api/auth/config'),
		/** `invite` is a group invite token, required when sign-ups are by invitation. */
		register: (email: string, password: string, currency?: string, invite?: string) =>
			signedIn(request('POST', '/api/auth/register', { email, password, currency, invite })),
		login: (email: string, password: string) =>
			signedIn(request('POST', '/api/auth/login', { email, password })),
		logout: () => request<void>('POST', '/api/auth/logout'),
		/** Sends a link to finish signing up with; only on servers that send email. */
		signUp: (email: string, invite?: string) =>
			request<void>('POST', '/api/auth/signup', { email, invite }),
		finishSignUp: (token: string, password: string, currency: string) =>
			signedIn(request('POST', '/api/auth/signup/finish', { token, password, currency })),
		/** Sends a link to the new address; `password` is the current one. */
		changeEmail: (email: string, password: string) =>
			request<void>('POST', '/api/auth/email', { email, password }),
		confirmEmail: (token: string) => request<User>('POST', '/api/auth/email/confirm', { token }),
		forgotPassword: (email: string) =>
			request<void>('POST', '/api/auth/password/forgot', { email }),
		/** Replaces the password and signs in. */
		resetPassword: (token: string, password: string) =>
			signedIn(request('POST', '/api/auth/password/reset', { token, password })),
		updatePreferences: (patch: Partial<Pick<User, 'currency' | 'theme' | 'displayName'>>) =>
			request<User>('PATCH', '/api/auth/me', patch),

		listSpaces: () => request<Space[]>('GET', '/api/spaces'),
		getSpace: (id: string) => request<SpaceDetail>('GET', `/api/spaces/${encodeURIComponent(id)}`),
		createSpace: (name: string, currency: string) =>
			request<SpaceDetail>('POST', '/api/spaces', { name, currency }),
		updateSpace: (id: string, patch: { name?: string; currency?: string }) =>
			request<SpaceDetail>('PATCH', `/api/spaces/${encodeURIComponent(id)}`, patch),
		deleteSpace: (id: string) =>
			request<void>('DELETE', `/api/spaces/${encodeURIComponent(id)}`),
		handOver: (id: string, userId: string) =>
			request<SpaceDetail>('POST', `/api/spaces/${encodeURIComponent(id)}/owner`, { userId }),
		removeMember: (id: string, userId: string) =>
			request<void>(
				'DELETE',
				`/api/spaces/${encodeURIComponent(id)}/members/${encodeURIComponent(userId)}`
			),
		createInvite: (id: string) =>
			request<{ id: string; token: string; expiresAt: string }>(
				'POST',
				`/api/spaces/${encodeURIComponent(id)}/invites`
			),
		cancelInvite: (id: string, inviteId: string) =>
			request<void>(
				'DELETE',
				`/api/spaces/${encodeURIComponent(id)}/invites/${encodeURIComponent(inviteId)}`
			),
		previewInvite: (token: string) =>
			request<InvitePreview>('POST', '/api/invites/preview', { token }),
		acceptInvite: (token: string) =>
			request<SpaceDetail>('POST', '/api/invites/accept', { token }),

		listCategories: () => request<Category[]>('GET', '/api/categories'),
		createCategory: (input: { name: string; icon: string; kind?: CategoryKind }) =>
			request<Category>('POST', '/api/categories', input),
		updateCategory: (
			id: string,
			input: Partial<{ name: string; icon: string; kind: CategoryKind }>
		) =>
			request<Category>('PATCH', `/api/categories/${encodeURIComponent(id)}`, input),
		deleteCategory: (id: string) =>
			request<void>('DELETE', `/api/categories/${encodeURIComponent(id)}`),

		listTransactions: (query: TransactionQuery = {}) =>
			request<Transaction[]>('GET', `/api/transactions${buildQuery({ ...query })}`),
		/** `utcOffset`: minutes ahead of UTC, so months are the reader's. */
		transactionSummary: (query: Pick<TransactionQuery, 'search' | 'category'>, utcOffset: number) =>
			request<TransactionSummary>(
				'GET',
				`/api/transactions/summary${buildQuery({ ...query, utc_offset: utcOffset })}`
			),
		/** Saved transactions with this amount around this date: likely the same one. */
		similarTransactions: (date: string, amount: number) =>
			request<Transaction[]>('GET', `/api/transactions/similar${buildQuery({ date, amount })}`),
		getTransaction: (id: string) =>
			request<Transaction>('GET', `/api/transactions/${encodeURIComponent(id)}`),
		createTransaction: (input: TransactionInput) =>
			request<Transaction>('POST', '/api/transactions', input),
		updateTransaction: (id: string, input: TransactionPatch) =>
			request<Transaction>('PATCH', `/api/transactions/${encodeURIComponent(id)}`, input),
		deleteTransaction: (id: string) =>
			request<void>('DELETE', `/api/transactions/${encodeURIComponent(id)}`),

		listBudgets: (month: string) =>
			request<Budget[]>(
				'GET',
				`/api/budgets${buildQuery({ month })}`
			),
		setBudget: (categoryId: string, monthlyLimit: number, month: string) =>
			request<Budget>(
				'PUT',
				`/api/budgets/${encodeURIComponent(categoryId)}${buildQuery({ month })}`,
				{ monthlyLimit }
			),
		deleteBudget: (categoryId: string, month: string) =>
			request<void>(
				'DELETE',
				`/api/budgets/${encodeURIComponent(categoryId)}${buildQuery({ month })}`
			),

		listShoppingLists: () => request<ShoppingListSummary[]>('GET', '/api/shopping-lists'),
		getShoppingList: (id: string) =>
			request<ShoppingList>('GET', `/api/shopping-lists/${encodeURIComponent(id)}`),
		createShoppingList: (name: string, items: ShoppingItemInput[] = []) =>
			request<ShoppingList>('POST', '/api/shopping-lists', { name, items }),
		updateShoppingList: (id: string, patch: Partial<{ name: string; completed: boolean }>) =>
			request<ShoppingList>('PATCH', `/api/shopping-lists/${encodeURIComponent(id)}`, patch),
		deleteShoppingList: (id: string) =>
			request<void>('DELETE', `/api/shopping-lists/${encodeURIComponent(id)}`),
		addShoppingItems: (id: string, items: ShoppingItemInput[]) =>
			request<ShoppingList>('POST', `/api/shopping-lists/${encodeURIComponent(id)}/items`, {
				items
			}),
		updateShoppingItem: (id: string, itemId: string, patch: ShoppingItemPatch) =>
			request<ShoppingList>(
				'PATCH',
				`/api/shopping-lists/${encodeURIComponent(id)}/items/${encodeURIComponent(itemId)}`,
				patch
			),
		deleteShoppingItem: (id: string, itemId: string) =>
			request<ShoppingList>(
				'DELETE',
				`/api/shopping-lists/${encodeURIComponent(id)}/items/${encodeURIComponent(itemId)}`
			),
		/** Saves the expense and removes the bought items in one step. */
		checkoutShoppingList: (id: string, itemIds: string[], transaction: TransactionInput) =>
			request<CheckoutResult>(
				'POST',
				`/api/shopping-lists/${encodeURIComponent(id)}/checkout`,
				{ itemIds, transaction }
			),

		/** `purpose: 'list'` reads a shopping list photo; it is never kept as receipt training data. */
		parseReceipt: (
			file: File,
			purpose: 'receipt' | 'list' = 'receipt'
		): Promise<ReceiptParseResult> => {
			const form = new FormData();
			if (purpose === 'list') form.set('purpose', 'list');
			form.set('image', file, file.name || 'receipt.jpg');
			return send<ReceiptParseResult>('POST', '/api/receipts/parse', {}, form);
		},

		spending: (from: string, to: string) =>
			request<Spending>('GET', `/api/analytics/spending${buildQuery({ from, to })}`),
		topItems: (from: string, to: string) =>
			request<CategoryTopItems[]>('GET', `/api/analytics/top-items${buildQuery({ from, to })}`),
		listPrices: (search = '') =>
			request<PriceSummary[]>('GET', `/api/prices${buildQuery({ search })}`),
		priceHistory: (name: string) =>
			request<PriceHistory>('GET', `/api/prices/history${buildQuery({ name })}`),
		/** `to` is the last day compared, in local time. */
		priceTrends: (months: 3 | 6, to: string) =>
			request<PriceTrends>('GET', `/api/prices/trends${buildQuery({ months, to })}`),
		productSuggestions: () => request<ProductSuggestion[]>('GET', '/api/products/suggestions'),
		mergeProduct: (name: string, into: string) =>
			request<{ name: string }>('POST', '/api/products/merge', { name, into }),
		undoMerge: (name: string) =>
			request<void>('DELETE', `/api/products/merge${buildQuery({ name })}`),
		separateProducts: (name: string, other: string) =>
			request<void>('POST', '/api/products/separate', { name, other })
	};
}

export const api = createApi(undefined, '', spaceId);
