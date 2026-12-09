import { describe, expect, it, vi } from 'vitest';
import { ApiError, buildQuery, createApi } from './api';

function mockFetch(status: number, body?: unknown) {
	return vi.fn(
		async () =>
			new Response(body === undefined ? null : JSON.stringify(body), {
				status,
				headers: { 'content-type': 'application/json' }
			})
	);
}

describe('buildQuery', () => {
	it('omits empty values and encodes the rest', () => {
		expect(buildQuery({})).toBe('');
		expect(buildQuery({ search: '', category: undefined })).toBe('');
		expect(buildQuery({ search: 'a b', sort: 'amount', direction: 'asc', limit: 5 })).toBe(
			'?search=a+b&sort=amount&direction=asc&limit=5'
		);
	});
});

describe('createApi', () => {
	it('sends JSON bodies and parses responses', async () => {
		const fetchFn = mockFetch(201, { id: 'c1', name: 'Health', icon: 'favorite' });
		const api = createApi(fetchFn as unknown as typeof fetch);

		const created = await api.createCategory({ name: 'Health', icon: 'favorite' });

		expect(created.id).toBe('c1');
		const [url, init] = fetchFn.mock.calls[0] as unknown as [string, RequestInit];
		expect(url).toBe('/api/categories');
		expect(init.method).toBe('POST');
		expect(init.body).toBe(JSON.stringify({ name: 'Health', icon: 'favorite' }));
	});

	it('resolves undefined for 204 responses and encodes ids', async () => {
		const fetchFn = mockFetch(204);
		const api = createApi(fetchFn as unknown as typeof fetch);

		await expect(api.deleteTransaction('a/b')).resolves.toBeUndefined();
		expect((fetchFn.mock.calls[0] as unknown as [string])[0]).toBe('/api/transactions/a%2Fb');
	});

	it('maps API error envelopes to ApiError', async () => {
		const fetchFn = mockFetch(409, { error: { code: 'conflict', message: 'in use' } });
		const api = createApi(fetchFn as unknown as typeof fetch);

		const error = await api.deleteCategory('cat_food').catch((e) => e);

		expect(error).toBeInstanceOf(ApiError);
		expect(error).toMatchObject({ status: 409, code: 'conflict', message: 'in use' });
	});

	it('uses cookies for auth endpoints and sends credentials', async () => {
		const fetchFn = mockFetch(200, { id: 'u1', email: 'user@example.com' });
		const api = createApi(fetchFn as unknown as typeof fetch);

		await api.login('user@example.com', 'correct horse battery');
		const [url, init] = fetchFn.mock.calls[0] as unknown as [string, RequestInit];
		expect(url).toBe('/api/auth/login');
		expect(init.method).toBe('POST');
		expect(init.credentials).toBe('include');
		expect(init.body).toBe(
			JSON.stringify({ email: 'user@example.com', password: 'correct horse battery' })
		);

		await api.logout();
		expect((fetchFn.mock.calls[1] as unknown as [string])[0]).toBe('/api/auth/logout');
	});

	it('upserts budgets by category and reads spending for a range', async () => {
		const fetchFn = mockFetch(200, { id: 'b1', categoryId: 'cat_food', monthlyLimit: 10 });
		const api = createApi(fetchFn as unknown as typeof fetch);

		await api.setBudget('cat_food', 10, '2026-12');
		const [url, init] = fetchFn.mock.calls[0] as unknown as [string, RequestInit];
		expect(url).toBe('/api/budgets/cat_food?month=2026-12');
		expect(init.method).toBe('PUT');
		expect(init.body).toBe(JSON.stringify({ monthlyLimit: 10 }));

		await api.listBudgets('2026-12');
		expect((fetchFn.mock.calls[1] as unknown as [string])[0]).toBe('/api/budgets?month=2026-12');

		await api.spending('2026-12-01', '2026-12-31');
		expect((fetchFn.mock.calls[2] as unknown as [string])[0]).toBe(
			'/api/analytics/spending?from=2026-12-01&to=2026-12-31'
		);
	});

	it('checks out ticked shopping items as one request', async () => {
		const fetchFn = mockFetch(201, { transaction: {}, list: {} });
		const api = createApi(fetchFn as unknown as typeof fetch);
		const transaction = {
			date: '2026-12-09T10:00:00.000Z',
			amount: 36000,
			category: 'cat_food',
			merchant: 'Superindo',
			note: '',
			items: []
		};

		await api.checkoutShoppingList('list/1', ['a', 'b'], transaction);
		const [url, init] = fetchFn.mock.calls[0] as unknown as [string, RequestInit];
		expect(url).toBe('/api/shopping-lists/list%2F1/checkout');
		expect(init.method).toBe('POST');
		expect(init.body).toBe(JSON.stringify({ itemIds: ['a', 'b'], transaction }));

		await api.updateShoppingItem('l1', 'i1', { unitPrice: null, checked: true });
		const [itemUrl, itemInit] = fetchFn.mock.calls[1] as unknown as [string, RequestInit];
		expect(itemUrl).toBe('/api/shopping-lists/l1/items/i1');
		expect(itemInit.body).toBe(JSON.stringify({ unitPrice: null, checked: true }));
	});

	it('marks list photos so the server does not keep them as receipt data', async () => {
		const fetchFn = mockFetch(200, { provider: 'local', receipt: { items: [] }, scanId: null });
		const api = createApi(fetchFn as unknown as typeof fetch);
		const file = new File([new Uint8Array([0xff, 0xd8, 0xff])], 'list.jpg', { type: 'image/jpeg' });

		await api.parseReceipt(file, 'list');
		const listForm = (fetchFn.mock.calls[0] as unknown as [string, RequestInit])[1].body as FormData;
		expect(listForm.get('purpose')).toBe('list');

		await api.parseReceipt(file);
		const receiptForm = (fetchFn.mock.calls[1] as unknown as [string, RequestInit])[1]
			.body as FormData;
		expect(receiptForm.get('purpose')).toBeNull();
	});
});
