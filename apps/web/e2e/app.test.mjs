// Browser click-through against a running API that serves the SPA
// (`cargo run --features embed-web`). Usage:
//   BASE=http://127.0.0.1:8080 CHROME=/usr/bin/google-chrome npm run e2e
// Add MAIL_DIR, the server's UANGKU_MAIL_DIR, when it is set: sign-ups then confirm email.
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { after, before, describe, it } from 'node:test';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';

const receiptPhoto = fileURLToPath(
	new URL('../../../crates/api/tests/fixtures/receipts/lawson_qris.jpg', import.meta.url)
);

const BASE = process.env.BASE ?? 'http://127.0.0.1:8080';
const CHROME = process.env.CHROME ?? '/usr/bin/google-chrome';
let email = `e2e-${Date.now()}@example.com`;
const password = 'correct horse battery';
const MAIL_DIR = process.env.MAIL_DIR;

let browser;
let page;
const consoleErrors = [];

before(async () => {
	browser = await chromium.launch({ executablePath: CHROME, args: ['--no-sandbox'] });
	page = await browser.newPage();
	page.on('pageerror', (e) => consoleErrors.push(`pageerror: ${e.message}`));
	page.on('console', (m) => {
		// The run provokes 401 (signed-out probe, wrong password) and 409 (deleting a used category).
		const expected = /status of (401|409)\b/.test(m.text());
		if (m.type() === 'error' && !expected) consoleErrors.push(m.text());
	});
});

after(async () => {
	await browser?.close();
});

/** SPA navigations replace history without a load event, so poll the URL. */
async function atUrl(pattern) {
	await page.waitForFunction(
		(source) => new RegExp(source).test(location.pathname + location.search),
		pattern.source
	);
}

/** The link to `path` in the email sent to `to`, once it is sent. */
async function emailedLink(to, path) {
	for (let i = 0; i < 50; i++) {
		for (const name of readdirSync(MAIL_DIR).filter((n) => n.endsWith('.txt') && n[0] !== '.')) {
			const mail = readFileSync(`${MAIL_DIR}/${name}`, 'utf8');
			const link = mail.startsWith(`To: ${to}\n`) && mail.match(/https?:\/\/\S+/)?.[0];
			if (link && new URL(link).pathname === path) return BASE + path + new URL(link).hash;
		}
		await new Promise((resolve) => setTimeout(resolve, 100));
	}
	throw new Error(`no email to ${to} with a ${path} link`);
}

/** Fills in the sign-up form, through the emailed link if the server sends any. */
async function signUp(who, address, currency) {
	await who.getByRole('heading', { name: 'Create account' }).waitFor();
	await who.getByLabel('Email').fill(address);
	if (MAIL_DIR) {
		await who.getByRole('button', { name: 'Send sign-up link' }).click();
		await who.getByText('We sent a message to').waitFor();
		await who.goto(await emailedLink(address, '/welcome'));
	}
	await who.getByLabel('Password', { exact: true }).fill(password);
	await who.getByLabel('Confirm password').fill(password);
	// Rupiah is preselected.
	assert.equal(await who.getByLabel('Currency').inputValue(), 'Rp');
	if (currency) await who.getByLabel('Currency').selectOption(currency);
	await who.getByRole('button', { name: 'Create account' }).click();
}

/** For writing straight to the API: what the app sends along with the cookie. */
async function csrfHeader() {
	const me = await (await page.request.get(`${BASE}/api/auth/me`)).json();
	return { 'x-csrf-token': me.csrfToken };
}

async function visit(path) {
	await page.goto(`${BASE}${path}`);
	await page.waitForSelector('h1');
}

async function addTransaction({ merchant, category, amount, items = [] }) {
	await visit('/transactions/new');
	await page.getByLabel('Category').selectOption(category);
	await page.getByLabel('Merchant').fill(merchant);
	if (items.length === 0) {
		await page.getByLabel(/^Amount/).fill(String(amount));
	}
	for (const [index, item] of items.entries()) {
		await page.getByRole('button', { name: 'Add item' }).click();
		await page.getByLabel(`Item ${index + 1}`, { exact: true }).fill(item.name);
		await page.getByLabel('Total').nth(index).fill(String(item.total));
	}
	await page.getByRole('button', { name: 'Save transaction' }).click();
	// Some steps reuse an amount on the same day, which rightly asks first.
	const different = page.getByRole('button', { name: 'It is different, save it' });
	await Promise.race([atUrl(/\/transactions$/), different.waitFor().catch(() => {})]);
	if (await different.isVisible()) await different.click();
	await atUrl(/\/transactions$/);
	await page.waitForSelector('.list');
}

describe('uangku web', () => {
	it('redirects a signed-out visitor to sign in, keeping the destination', async () => {
		await page.goto(`${BASE}/budgets`);
		await atUrl(/\/login\?next=%2Fbudgets/);
	});

	it('registers and lands on the dashboard with an honest empty state', async () => {
		await page.getByRole('link', { name: 'Create one' }).click();
		// This run starts in dollars and switches later.
		await signUp(page, email, '$');
		// Signing up continues to the page first asked for.
		await atUrl(/\/budgets$/);
		await visit('/dashboard');
		await page.getByText('No budgets apply to this month.').waitFor();
	});

	it('derives the amount from line items', async () => {
		await addTransaction({
			merchant: 'Yogya Junction',
			category: 'cat_food',
			items: [
				{ name: 'Milk 1L', total: 18.5 },
				{ name: 'Bread', total: 12 }
			]
		});
		const row = page.locator('.row', { hasText: 'Yogya Junction' });
		assert.match(await row.textContent(), /\$30\.50/);
		assert.match(await row.textContent(), /2 items/);
	});

	it('records a plain amount and an unbudgeted category', async () => {
		await addTransaction({ merchant: 'Grab', category: 'cat_transport', amount: 20 });
		await page.locator('.row', { hasText: 'Grab' }).waitFor();
	});

	it('saves a budget for the shown month and shows progress with the pace marker', async () => {
		await visit('/budgets');
		assert.ok(await page.getByRole('button', { name: 'Save budgets' }).isDisabled(), 'nothing to save yet');
		await page.locator('#budget-cat_food').fill('100');
		await page.getByRole('button', { name: 'Save budgets' }).click();
		await page.getByText(/Saved Food & Dining from/).waitFor();
		await page.waitForFunction(
			() => document.querySelector('#budget-cat_food')?.value === '100'
		);

		await visit('/dashboard');
		await page.getByText('Left to spend').waitFor();
		const figure = (await page.locator('.figure').textContent()).trim();
		assert.equal(figure, '$69.50', 'only budgeted spending counts');
		assert.equal(await page.locator('.pace').count(), 2, 'overall bar and the food bar');
		assert.match(await page.locator('main').textContent(), /Spent without a budget/);
		assert.match(await page.locator('main').textContent(), /Transportation/);
	});

	it('keeps a past month free of the current budget and of pace markers', async () => {
		await page.getByRole('button', { name: 'Previous month' }).click();
		await page.getByText('No budgets apply to this month.').waitFor();
		assert.equal(await page.locator('.pace').count(), 0);
		await page.getByRole('button', { name: 'Back to this month' }).click();
		await page.getByText('Left to spend').waitFor();
	});

	it('answers the analytics question with real totals', async () => {
		await visit('/analytics');
		await page.getByRole('heading', { name: 'How much did I spend each day?' }).waitFor();
		assert.match(await page.locator('.summary').textContent(), /\$50\.50/);
		await page.getByRole('button', { name: 'This year' }).click();
		await page.getByRole('heading', { name: /each (day|month)\?/ }).waitFor();
	});

	it('stores currency and theme on the account', async () => {
		await visit('/settings');
		await page.getByLabel('Rp').check();
		await page.getByText('Currency saved.').waitFor();
		await page.getByLabel('Dark').check();
		await page.getByText('Theme saved.').waitFor();
		assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), 'dark');

		await visit('/transactions');
		// Exact amounts in the ledger; Rupiah has no cents, so 50.50 shows as Rp51.
		assert.match(await page.locator('.summary').textContent(), /Rp51 spent/);
	});

	it('renames a category and refuses to delete one in use with a reason', async () => {
		await visit('/categories');
		page.once('dialog', (d) => d.accept());
		await page.locator('.row', { hasText: 'Food & Dining' }).getByRole('button', { name: 'Delete' }).click();
		await page.locator('.error').waitFor();
		assert.match(await page.locator('.error').textContent(), /used by transactions/);

		await page.getByRole('button', { name: 'Edit Salary' }).click();
		await page.getByLabel('Name for Salary').fill('Wages');
		await page.getByRole('button', { name: 'Save' }).click();
		await page.locator('.row', { hasText: 'Wages' }).waitFor();
		assert.match(
			await page.locator('section', { has: page.getByRole('heading', { name: 'Income' }) }).textContent(),
			/Wages/
		);
	});

	it('records income apart from spending and offers it no budget', async () => {
		await addTransaction({ merchant: 'PT Kerja', category: 'cat_salary', amount: 5000 });
		const row = page.locator('.row', { hasText: 'PT Kerja' });
		assert.match(await row.textContent(), /\+Rp5\.000/);
		assert.match(await row.textContent(), /Income/);
		assert.doesNotMatch(await page.locator('.summary').textContent(), /Rp5\.051 spent/);
		assert.match(await page.locator('.summary').textContent(), /Rp5\.000 received/);

		await visit('/budgets');
		assert.equal(await page.locator('#budget-cat_salary').count(), 0);
		assert.match(await page.locator('main').textContent(), /Income categories \(Wages\) have no budget/);
	});

	it('keeps a total that differs from its items when the transaction is edited', async () => {
		await addTransaction({
			merchant: 'Hypermart',
			category: 'cat_food',
			items: [
				{ name: 'Rice 5kg', total: 70 },
				{ name: 'Cooking oil', total: 30 }
			]
		});
		const row = () => page.locator('.row', { hasText: 'Hypermart' });
		assert.match(await row().textContent(), /Rp100/);

		// A discount: the paid total is less than the items.
		await row().click();
		await page.getByRole('heading', { name: 'Edit transaction' }).waitFor();
		await page.getByLabel(/^Amount/).fill('95');
		assert.match(await page.locator('#amount-note').textContent(), /less than the 2 items/);
		await page.getByRole('button', { name: 'Save transaction' }).click();
		await atUrl(/\/transactions$/);
		assert.match(await row().textContent(), /Rp95\b/);

		// Opening and saving again must not replace it with the item sum.
		await row().click();
		await page.getByRole('heading', { name: 'Edit transaction' }).waitFor();
		assert.equal(await page.getByLabel(/^Amount/).inputValue(), '95');
		await page.getByRole('button', { name: 'Save transaction' }).click();
		await atUrl(/\/transactions$/);
		assert.match(await row().textContent(), /Rp95\b/);

		// Deleting lives on the transaction itself, not on every row of the list.
		assert.equal(await row().getByRole('button').count(), 0);
		await row().click();
		page.once('dialog', (d) => d.accept());
		await page.getByRole('button', { name: 'Delete transaction' }).click();
		await atUrl(/\/transactions$/);
		await page.locator('.list').waitFor();
		assert.equal(await row().count(), 0);
	});

	it('reads a receipt photo, reviews the draft, and saves it', async () => {
		await visit('/scanner');
		await page.setInputFiles('input[type=file]', receiptPhoto);
		await page.getByRole('button', { name: 'Read receipt' }).click();
		await page.getByRole('heading', { name: 'Check what was read' }).waitFor();

		const review = await page.locator('section').nth(1).textContent();
		assert.match(review, /Read from a test fixture/);
		assert.match(review, /Rp13\.000/);
		assert.match(review, /LW S CARB TRFLE/);
		assert.match(await page.textContent('body'), /Text read from the image/);

		await page.getByRole('button', { name: 'Save transaction' }).click();
		await atUrl(/\/transactions$/);
		const row = page.locator('.row', { hasText: 'Lawson' });
		await row.waitFor();
		assert.match(await row.textContent(), /Rp13\.000/);
	});

	it('plans a shopping list, ticks items off, and turns them into one expense', async () => {
		await visit('/lists');
		await page.getByText('No shopping lists yet').waitFor();
		await page.getByLabel('New list').fill('Weekend groceries');
		await page.getByRole('button', { name: 'Create list' }).click();
		await page.getByRole('heading', { name: 'Weekend groceries' }).waitFor();

		for (const [name, quantity, price] of [
			['Milk', '2', '18000'],
			['Bread', '1', '15000'],
			['Eggs', '1', '']
		]) {
			await page.getByLabel('Item', { exact: true }).fill(name);
			await page.getByLabel('Quantity').first().fill(quantity);
			await page.getByLabel(/^Unit price/).first().fill(price);
			await page.getByRole('button', { name: 'Add to list' }).click();
			await page.locator('.item', { hasText: name }).waitFor();
		}
		assert.match(await page.locator('.status').textContent(), /0 of 3 checked/);
		assert.match(await page.locator('.item', { hasText: 'Milk' }).textContent(), /2 × Rp18\.000 = Rp36\.000/);
		assert.match(await page.locator('.item', { hasText: 'Eggs' }).textContent(), /No price yet/);

		// Edit a price inline; the line total follows quantity × price.
		await page.getByRole('button', { name: 'Edit Bread' }).click();
		await page.locator('.edit').getByLabel(/^Unit price/).fill('16000');
		await page.getByRole('button', { name: 'Save item' }).click();
		await page.locator('.item', { hasText: '1 × Rp16.000 = Rp16.000' }).waitFor();

		await page.getByRole('button', { name: 'Delete Eggs' }).click();
		await page.locator('.item', { hasText: 'Eggs' }).waitFor({ state: 'detached' });

		await page.locator('.item', { hasText: 'Milk' }).getByRole('checkbox').check();
		await page.getByRole('button', { name: /Create expense \(1 · Rp36\.000\)/ }).waitFor();
		await page.getByRole('button', { name: /Create expense/ }).click();
		await page.getByRole('heading', { name: 'Check the expense' }).waitFor();
		await page.getByLabel('Merchant').fill('Superindo');
		await page.getByRole('button', { name: 'Save transaction' }).click();
		await page.getByText('Expense saved and 1 item removed from the list.').waitFor();
		assert.match(await page.locator('.status').textContent(), /0 of 1 checked/);

		// Buying the last item completes the list.
		await page.locator('.item', { hasText: 'Bread' }).getByRole('checkbox').check();
		await page.getByRole('button', { name: /Create expense/ }).click();
		await page.getByRole('button', { name: 'Save transaction' }).click();
		await page.getByText(/marked as done/).waitFor();

		await visit('/lists');
		assert.match(await page.locator('.row', { hasText: 'Weekend groceries' }).textContent(), /Completed/);
		await visit('/transactions');
		await page.locator('.row', { hasText: 'Superindo' }).waitFor();
	});

	it('shows what was bought most, what it cost, and money in and out', async () => {
		await visit('/analytics');
		const top = page.locator('section', {
			has: page.getByRole('heading', { name: 'What do I buy most?' })
		});
		await top.waitFor();
		// The shopping list checkout bought 2 x Rp18.000 of milk earlier in this run.
		assert.match(await top.textContent(), /Milk/);
		await top.getByRole('link', { name: 'Milk', exact: true }).click();
		await atUrl(/\/prices\/item\?name=Milk$/);
		await page.getByRole('heading', { name: 'Milk', exact: true }).waitFor();
		assert.match(await page.locator('.focus').textContent(), /Rp18\.000/);
		assert.match(await page.locator('main').textContent(), /Bought only at Superindo/);

		await visit('/prices');
		await page.getByLabel('Search items').fill('MILK');
		await page.locator('.row', { hasText: 'Milk 1 L' }).waitFor();
		assert.equal(await page.locator('.row').count(), 2, 'Milk and Milk 1L');

		// Salary was recorded this month, so the dashboard shows money in and out.
		await visit('/dashboard');
		const flow = page.locator('section', { has: page.getByRole('heading', { name: 'Money in and out' }) });
		assert.match(await flow.textContent(), /Received\s*Rp5K/);
	});

	it('joins one product printed two ways, remembers the answer, and undoes it', async () => {
		for (const name of ['POP MIE PD.DWR AYM75', 'POP MIE PEDAS DOWER AYAM 75G']) {
			await addTransaction({
				merchant: 'Indomaret',
				category: 'cat_food',
				items: [{ name, total: 5200 }]
			});
		}
		await visit('/prices');
		const row = (name) => page.locator('.row', { hasText: name });
		await row('Pop Mie Pd Dwr Ayam 75 g').waitFor();
		await page.getByRole('button', { name: /is the same as/ }).click();
		await page.getByText('Same product?').waitFor({ state: 'detached' });
		// Bought equally often, so the fuller name is kept.
		await row('Pop Mie Pedas Dower Ayam 75 g').filter({ hasText: 'Bought 2 times' }).waitFor();

		await page.locator('.row', { hasText: 'Pop Mie' }).click();
		await page.getByRole('button', { name: /Separate Pop Mie .* again/ }).click();
		await page.getByRole('button', { name: /Separate/ }).waitFor({ state: 'detached' });

		// By hand, from the item page.
		const other = await page.locator('select option', { hasText: 'Pop Mie' }).textContent();
		await page.getByLabel('This is the same product as').selectOption(other);
		await page.getByRole('button', { name: 'Join their prices' }).click();
		await page.getByRole('heading', { name: other, level: 1 }).waitFor();
		await page.getByText(/^Includes Pop Mie/).waitFor();
		await visit('/prices');
		await row('Bought 2 times').filter({ hasText: 'Pop Mie' }).waitFor();
		assert.equal(await page.getByText('Same product?').count(), 0);
	});

	it('says whether usual items got dearer, and where', async () => {
		const day = (monthsAgo) => {
			const d = new Date();
			d.setDate(1);
			d.setMonth(d.getMonth() - monthsAgo);
			return d.toISOString();
		};
		const headers = await csrfHeader();
		const buy = async (monthsAgo, merchant, prices) => {
			const response = await page.request.post(`${BASE}/api/transactions`, {
				headers,
				data: {
					date: day(monthsAgo),
					amount: Object.values(prices).reduce((a, b) => a + b, 0),
					category: 'cat_food',
					merchant,
					items: Object.entries(prices).map(([name, total]) => ({ name, unitPrice: total, total }))
				}
			});
			assert.equal(response.status(), 201);
		};
		await buy(4, 'Indomaret', { 'LE MINERALE 600ML': 3000, 'SOVIA M/GORENG 2L': 20000, 'ABC ORANGE 525ML': 10000 });
		await buy(1, 'Indomaret', { 'LE MINERALE 600ML': 3300, 'SOVIA M/GORENG 2L': 22000, 'ABC ORANGE 525ML': 11000 });
		await buy(1, 'Alfamart', { 'LE MINERALE 600ML': 9000 });

		await visit('/analytics');
		const trends = page.locator('section', {
			has: page.getByRole('heading', { name: 'Are my usual items getting dearer?' })
		});
		await trends.getByText('10% dearer.').waitFor();
		assert.match(await trends.textContent(), /Indomaret · Rp3\.000 to Rp3\.300/);
		await trends.getByRole('button', { name: '6 months' }).click();
		await trends.getByText('Nothing to compare yet.').waitFor();

		await visit('/prices/item?name=Le%20Minerale%20600%20ml');
		await page.getByText(/Indomaret: \+10% over the last 3 months/).waitFor();
		await page.getByRole('button', { name: 'Alfamart' }).click();
		await page.getByText(/Alfamart: not bought often enough/).waitFor();
	});

	it('warns before saving the same receipt twice, and keeps item discounts', async () => {
		const scan = async () => {
			await visit('/scanner');
			await page.setInputFiles('input[type=file]', receiptPhoto);
			await page.getByRole('button', { name: 'Read receipt' }).click();
			await page.getByRole('heading', { name: 'Check what was read' }).waitFor();
		};
		// This receipt was saved earlier in the run, so it warns as soon as it is read.
		await scan();
		await page.getByText('You may already have this one.').waitFor();
		await page.getByRole('button', { name: 'Save transaction' }).click();
		await page.getByText('You may already have this one.').waitFor();
		assert.match(page.url(), /scanner/);

		// A different amount is a different purchase. It also has a discounted item.
		await page.getByLabel(/^Amount/).fill('12345');
		await page.getByText('You may already have this one.').waitFor({ state: 'detached' });
		if ((await page.getByLabel('Discount').count()) === 0)
			await page.getByRole('button', { name: 'Add discounts' }).click();
		await page.getByLabel('Discount').first().fill('2000');
		await page.getByText(/655 less than the item/).waitFor();
		await page.getByRole('button', { name: 'Save transaction' }).click();
		await atUrl(/\/transactions$/);
		await page.locator('.row', { hasText: 'Rp12.345' }).click();
		await page.getByRole('heading', { name: 'Edit transaction' }).waitFor();
		assert.equal(await page.getByLabel('Discount').first().inputValue(), '2.000');
	});

	it('loads more than one page of transactions and totals all of them', async () => {
		const headers = await csrfHeader();
		for (let i = 0; i < 101; i++) {
			const response = await page.request.post(`${BASE}/api/transactions`, {
				headers,
				data: { date: '2020-03-15T05:00:00Z', amount: 1000 + i, category: 'cat_food', merchant: 'Bulk' }
			});
			assert.equal(response.status(), 201);
		}
		await visit('/transactions');
		await page.getByLabel('Search').fill('Bulk');
		await page.getByText('100 of 101 shown, Rp106.050 spent').waitFor();
		await page.getByRole('button', { name: 'Show 1 more' }).click();
		await page.getByText('101 shown, Rp106.050 spent', { exact: true }).waitFor();
		assert.equal(await page.locator('.row').count(), 101);
		assert.equal(await page.getByRole('button', { name: /^Show/ }).count(), 0);
	});

	it('shares a group by invite link, live, and keeps personal records apart', async () => {
		await visit('/groups');
		await page.getByLabel('New group').fill('Bali trip');
		await page.getByRole('button', { name: 'Create group' }).click();
		await page.getByRole('heading', { name: 'Bali trip', level: 1 }).waitFor();
		await page.getByRole('button', { name: 'Create invite link' }).click();
		const link = await page.getByLabel('Invite link').inputValue();
		assert.match(link, /\/join#[0-9a-f]{64}$/);

		// A friend with no account opens the link, signs up, and lands on the invite.
		const friend = await (await browser.newContext()).newPage();
		await friend.goto(link);
		await friend.waitForURL(/\/login/);
		await friend.getByRole('link', { name: 'Create one' }).click();
		await signUp(friend, `budi-${Date.now()}@example.com`);
		await friend.getByText(/invited you/).waitFor();
		await friend.getByRole('button', { name: 'Join Bali trip' }).click();
		await friend.getByRole('heading', { name: 'Dashboard' }).waitFor();
		const working = friend.getByLabel('Working in');
		assert.equal(await working.locator('option:checked').textContent(), 'Bali trip');

		// The owner adds to the group; the form says where it goes.
		await page.getByRole('button', { name: 'Open Bali trip' }).click();
		await page.getByRole('heading', { name: 'Dashboard' }).waitFor();
		await visit('/transactions/new');
		await page.getByLabel('Category').selectOption('cat_food');
		await page.getByLabel('Merchant').fill('Warung Made');
		await page.getByLabel(/^Amount/).fill('90000');
		await page.getByRole('button', { name: 'Save to Bali trip' }).click();
		await atUrl(/\/transactions$/);
		await page.locator('.row', { hasText: 'Warung Made' }).waitFor();
		assert.equal(await page.locator('.row').count(), 1, 'no personal records in the group');

		await friend.goto(`${BASE}/transactions`);
		await friend.locator('.row', { hasText: 'Warung Made' }).waitFor();
		assert.match(await friend.locator('.row').textContent(), /added by e2e-/);

		// Both open the same transaction; the second to save is told instead of undoing it.
		await friend.locator('.row', { hasText: 'Warung Made' }).click();
		await friend.getByLabel(/^Amount/).waitFor();
		const opened = friend.url();
		await visit(new URL(opened).pathname);
		await page.getByLabel(/^Amount/).fill('95000');
		await page.getByRole('button', { name: 'Save to Bali trip' }).click();
		await atUrl(/\/transactions$/);
		await friend.getByLabel('Merchant').fill('Warung Budi');
		await friend.getByRole('button', { name: 'Save to Bali trip' }).click();
		await friend.getByText('Someone else changed this while you were editing it').waitFor();
		await friend.getByRole('button', { name: 'Show their version' }).click();
		await friend.getByText('Someone else changed this').waitFor({ state: 'detached' });
		assert.equal(await friend.getByLabel(/^Amount/).inputValue(), '95.000');
		assert.equal(await friend.getByLabel('Merchant').inputValue(), 'Warung Made');

		// A tick by one shows up for the other without reloading.
		await visit('/lists');
		await page.getByLabel('New list').fill('Beach');
		await page.getByRole('button', { name: 'Create list' }).click();
		await page.getByRole('heading', { name: 'Beach' }).waitFor();
		await page.getByLabel('Item', { exact: true }).fill('Sunscreen');
		await page.getByRole('button', { name: 'Add to list' }).click();
		await page.locator('.item', { hasText: 'Sunscreen' }).waitFor();
		await friend.goto(page.url());
		await friend.locator('.item', { hasText: 'Sunscreen' }).getByRole('checkbox').check();
		await friend.getByText('1 of 1 checked').waitFor();
		await page.getByText('1 of 1 checked').waitFor({ timeout: 12000 });

		// Both buy it at once: one expense, and the other sees the list as it is.
		for (const who of [page, friend]) {
			await who.getByRole('button', { name: /^Buy|expense/i }).first().click();
			await who.locator('#checkout-title').waitFor();
			await who.getByLabel('Category').selectOption('cat_food');
			// Different, or the second is asked about a duplicate.
			await who.getByLabel(/^Amount/).fill(who === page ? '30000' : '31000');
		}
		const save = (who) => who.getByRole('button', { name: 'Save to Bali trip' });
		await Promise.all([save(page).click(), save(friend).click()]);
		const bought = (who) => who.getByText('Expense saved').waitFor().then(() => 'bought');
		const late = (who) => who.getByText('Someone else changed that').waitFor().then(() => 'late');
		const outcome = await Promise.all(
			[page, friend].map((who) => Promise.race([bought(who), late(who)]))
		);
		assert.deepEqual(outcome.sort(), ['bought', 'late']);

		// The friend sees none of the owner's personal records, and the link is spent.
		await friend.getByLabel('Working in').selectOption({ label: 'Personal' });
		await friend.getByRole('heading', { name: 'Dashboard' }).waitFor();
		await friend.goto(`${BASE}/transactions`);
		await friend.getByText('No transactions yet.').waitFor();
		await friend.goto(`${BASE}/settings`);
		await friend.goto(link);
		await friend.getByText(/has been used, cancelled/).waitFor();

		// Removed, the friend loses the group at once.
		const groupUrl = await page.evaluate(() => `/groups/${sessionStorage.getItem('uangku.space')}`);
		await visit(groupUrl);
		page.once('dialog', (d) => d.accept());
		await page.getByRole('button', { name: /^Remove budi/ }).click();
		await page.getByRole('button', { name: /^Remove budi/ }).waitFor({ state: 'detached' });
		await friend.goto(`${BASE}/groups`);
		await friend.getByText('No groups yet.').waitFor();
		await friend.context().close();

		await page.getByLabel('Working in').selectOption({ label: 'Personal' });
		await page.getByRole('heading', { name: 'Dashboard' }).waitFor();
		await visit('/transactions');
		assert.equal(await page.locator('.row', { hasText: 'Warung Made' }).count(), 0);
	});

	it('explains invite-only sign-ups, and lets an invited person through', async () => {
		const visitor = await (await browser.newContext()).newPage();
		await visitor.route('**/api/auth/config', (route) => route.fulfill({ json: { openRegistration: false, sendsEmail: false } }));
		await visitor.goto(`${BASE}/register`);
		await visitor.getByText('Sign-ups are by invitation.').waitFor();
		assert.equal(await visitor.getByLabel('Email').count(), 0);
		await visitor.goto(`${BASE}/register?next=${encodeURIComponent(`/join#${'a'.repeat(64)}`)}`);
		await visitor.getByLabel('Email').waitFor();
		await visitor.context().close();
	});

	it('fits a 375px screen on every page without horizontal overflow', async () => {
		await page.setViewportSize({ width: 375, height: 800 });
		const titles = new Set();
		for (const path of [
			'/dashboard',
			'/transactions',
			'/transactions/new',
			'/analytics',
			'/budgets',
			'/categories',
			'/settings',
			'/scanner',
			'/lists',
			'/prices',
			'/groups'
		]) {
			await visit(path);
			await page.waitForLoadState('networkidle');
			const overflow = await page.evaluate(
				() => document.documentElement.scrollWidth - document.documentElement.clientWidth
			);
			assert.equal(overflow, 0, `${path} overflows by ${overflow}px`);
			assert.equal(await page.locator('h1').count(), 1, `${path} has one h1`);
			titles.add(await page.title());
		}
		assert.equal(titles.size, 11, 'every page has its own title');
		await page.setViewportSize({ width: 1000, height: 800 });
	});

	it('signs out, guards pages, and signs back in to the same data', async () => {
		await visit('/dashboard');
		await page.getByRole('button', { name: 'Sign out' }).click();
		await atUrl(/\/login/);
		await page.goto(`${BASE}/transactions`);
		await atUrl(/\/login\?next=%2Ftransactions/);

		await page.getByLabel('Email').fill(email);
		await page.getByLabel('Password').fill('not the password');
		await page.getByRole('button', { name: 'Sign in' }).click();
		await page.locator('.error').waitFor();

		await page.getByLabel('Password').fill(password);
		await page.getByRole('button', { name: 'Sign in' }).click();
		await atUrl(/\/transactions/);
		await page.locator('.row', { hasText: 'Yogya Junction' }).waitFor();
	});

	it('moves to another email address, and says nothing about taken ones', { skip: !MAIL_DIR }, async () => {
		// Trying to sign up again looks the same as the first time.
		const visitor = await (await browser.newContext()).newPage();
		await visitor.goto(`${BASE}/register`);
		await visitor.getByLabel('Email').fill(email);
		await visitor.getByRole('button', { name: 'Send sign-up link' }).click();
		await visitor.getByText('We sent a message to').waitFor();
		await visitor.context().close();
		await emailedLink(email, '/login');

		const moved = `moved-${Date.now()}@example.com`;
		await visit('/settings');
		await page.getByLabel('New email').fill(moved);
		await page.getByLabel('Current password').fill(password);
		await page.getByRole('button', { name: 'Change email' }).click();
		await page.getByText('We sent a message to').waitFor();
		await page.goto(await emailedLink(moved, '/email'));
		await page.getByText('From now on, sign in with').waitFor();
		await page.getByText(`Signed in as ${moved}`).waitFor();
		email = moved;
	});

	it('resets a forgotten password by email', { skip: !MAIL_DIR }, async () => {
		const visitor = await (await browser.newContext()).newPage();
		await visitor.setViewportSize({ width: 375, height: 800 });
		await visitor.goto(`${BASE}/login`);
		await visitor.getByRole('link', { name: 'Forgot your password?' }).click();
		await visitor.getByRole('heading', { name: 'Reset password' }).waitFor();
		await visitor.getByLabel('Email').fill(email);
		await visitor.getByRole('button', { name: 'Send reset link' }).click();
		await visitor.getByText('is on its way').waitFor();

		const link = await emailedLink(email, '/reset');
		await visitor.goto(link);
		await visitor.getByLabel('New password').fill('another long password');
		await visitor.getByLabel('Confirm password').fill('another long password');
		await visitor.getByRole('button', { name: 'Save password' }).click();
		await visitor.getByRole('heading', { name: 'Dashboard' }).waitFor();
		// The other browser is signed out, and the link is spent.
		await page.goto(`${BASE}/dashboard`);
		await atUrl(/\/login/);
		await visitor.goto(link);
		await visitor.getByLabel('New password').fill('a third long password');
		await visitor.getByLabel('Confirm password').fill('a third long password');
		await visitor.getByRole('button', { name: 'Save password' }).click();
		await visitor.getByRole('link', { name: 'Get a new link' }).waitFor();
		await visitor.context().close();
	});

	it('logged no console errors along the way', () => {
		assert.deepEqual(consoleErrors, []);
	});
});
