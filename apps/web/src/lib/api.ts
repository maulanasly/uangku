import { spaceId } from './space-id.js';
import type {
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

	async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
		const response = await fetchFn(`${base}${path}`, {
			method,
			credentials: 'include',
			headers: {
				...inSpace(),
				...(body === undefined ? {} : { 'content-type': 'application/json' })
			},
			body: body === undefined ? undefined : JSON.stringify(body)
		});

		if (response.status === 204) return undefined as T;

		const text = await response.text();
		const data = text ? JSON.parse(text) : null;
		if (!response.ok) {
			const error = data?.error;
			throw new ApiError(
				response.status,
				error?.code ?? 'unknown',
				error?.message ?? `Request failed (${response.status})`
			);
		}
		return data as T;
	}

	return {
		me: () => request<User>('GET', '/api/auth/me'),
		authConfig: () => request<{ openRegistration: boolean }>('GET', '/api/auth/config'),
		/** `invite` is a group invite token, required when sign-ups are by invitation. */
		register: (email: string, password: string, currency?: string, invite?: string) =>
			request<User>('POST', '/api/auth/register', { email, password, currency, invite }),
		login: (email: string, password: string) =>
			request<User>('POST', '/api/auth/login', { email, password }),
		logout: () => request<void>('POST', '/api/auth/logout'),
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
		updateTransaction: (id: string, input: Partial<TransactionInput>) =>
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
		parseReceipt: async (
			file: File,
			purpose: 'receipt' | 'list' = 'receipt'
		): Promise<ReceiptParseResult> => {
			const form = new FormData();
			if (purpose === 'list') form.set('purpose', 'list');
			form.set('image', file, file.name || 'receipt.jpg');
			const response = await fetchFn(`${base}/api/receipts/parse`, {
				method: 'POST',
				credentials: 'include',
				headers: inSpace(),
				body: form
			});
			const text = await response.text();
			const data = text ? JSON.parse(text) : null;
			if (!response.ok) {
				const error = data?.error;
				throw new ApiError(
					response.status,
					error?.code ?? 'unknown',
					error?.message ?? `Request failed (${response.status})`
				);
			}
			return data as ReceiptParseResult;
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
