export type TransactionType = 'expense' | 'income';

export type ThemePreference = 'system' | 'light' | 'dark';

export interface User {
	id: string;
	email: string;
	currency: string;
	theme: ThemePreference;
	/** Shown to other members of a group; empty uses the start of the email. */
	displayName: string;
}

/** How the API answers a sign-in; the token goes with every change. */
export interface SignedIn extends User {
	csrfToken: string;
}

export interface AuthConfig {
	openRegistration: boolean;
	/** Sign-ups start with an email, and a forgotten password can be reset by one. */
	sendsEmail: boolean;
}

export type CategoryKind = 'expense' | 'income';

export interface Category {
	id: string;
	name: string;
	icon: string;
	/** A transaction's type follows its category; only spending categories take budgets. */
	kind: CategoryKind;
}

export interface Budget {
	id: string;
	categoryId: string;
	categoryName: string;
	monthlyLimit: number;
}

export interface TransactionItem {
	id: string;
	transactionId: string;
	name: string;
	quantity: number;
	unitPrice: number | null;
	weight: number | null;
	/** The printed line total, before `discount`. */
	total: number;
	/** Taken off this line. */
	discount: number;
	position: number;
}

export interface Transaction {
	id: string;
	date: string;
	amount: number;
	category: string;
	merchant: string;
	note: string;
	receiptImagePath: string | null;
	type: TransactionType;
	/** Who added it, for groups; null once their account is gone. */
	addedBy: string | null;
	/** Grows with every edit. */
	version: number;
	items: TransactionItem[];
}

export interface ItemInput {
	name: string;
	quantity?: number;
	unitPrice?: number | null;
	weight?: number | null;
	total: number;
	discount?: number;
}

export interface TransactionInput {
	date: string;
	amount: number;
	category: string;
	merchant: string;
	note: string;
	type?: TransactionType;
	items: ItemInput[];
	/** The receipt scan this was saved from, when the server kept it for training. */
	scanId?: string;
	/** The user confirmed the saved values match the receipt. */
	scanVerified?: boolean;
}

/** `version` is the one being edited: the save is refused if a newer one exists. */
export type TransactionPatch = Partial<TransactionInput> & { version?: number };

export interface TransactionQuery {
	search?: string;
	category?: string;
	sort?: 'date' | 'amount';
	direction?: 'asc' | 'desc';
	limit?: number;
	offset?: number;
}

export interface SpendingPoint {
	key: string;
	amount: number;
}

export interface CategorySpending {
	category: string;
	name: string;
	amount: number;
}

export interface Spending {
	from: string;
	to: string;
	/** Spending only. */
	total: number;
	previousTotal: number;
	/** Income in the same range, never part of `total`. */
	received: number;
	isDaily: boolean;
	points: SpendingPoint[];
	categories: CategorySpending[];
}

export interface ReceiptItem {
	name: string;
	quantity: number;
	unitPrice: number | null;
	weight: number | null;
	total: number;
	itemCode?: string | null;
	discountAmount?: number | null;
	status?: 'purchased' | 'cancelled' | null;
}

export interface ReceiptDraft {
	merchant: string | null;
	date: string | null;
	amount: number | null;
	items: ReceiptItem[];
	storeAddress: string | null;
	receiptId: string | null;
	paymentMethod: string | null;
	subtotal: number | null;
	totalDiscount: number | null;
	changeDue: number | null;
	reconciliationWarning: string | null;
	rawText: string | null;
}

export interface ReceiptParseResult {
	provider: 'local' | 'llm' | 'fixture';
	receipt: ReceiptDraft;
	/** Set when the server kept this scan as training data. */
	scanId: string | null;
	/** The transaction an earlier scan of this same photo was saved as. */
	previousTransactionId: string | null;
}

export interface ShoppingListSummary {
	id: string;
	name: string;
	date: string;
	completed: boolean;
	itemCount: number;
	checkedCount: number;
	estimatedTotal: number;
}

export interface ShoppingListItem {
	id: string;
	name: string;
	quantity: number;
	unitPrice: number | null;
	/** Quantity × unit price when priced; otherwise the estimate entered or scanned. */
	total: number;
	checked: boolean;
	position: number;
}

export interface ShoppingList extends ShoppingListSummary {
	items: ShoppingListItem[];
}

export interface ShoppingItemInput {
	name: string;
	quantity?: number;
	unitPrice?: number | null;
	total?: number | null;
}

export interface ShoppingItemPatch extends Partial<ShoppingItemInput> {
	checked?: boolean;
}

export interface CheckoutResult {
	transaction: Transaction;
	list: ShoppingList;
}

export interface TopItem {
	name: string;
	total: number;
	purchaseCount: number;
}

export interface CategoryTopItems {
	category: string;
	name: string;
	itemsTotal: number;
	items: TopItem[];
}

export interface PriceSummary {
	/** Readable product name with size, e.g. `Kanzler Singles Keju 65 g`. */
	name: string;
	size: string | null;
	purchaseCount: number;
	lastDate: string;
	lastMerchant: string;
	latestUnitPrice: number;
	latestPerHundred: number | null;
	/** `100 ml` or `100 g`. */
	perBasis: string | null;
}

export interface PricePoint {
	transactionId: string;
	date: string;
	merchant: string;
	/** The shop prices compare by: the chain when there is one. */
	shop: string;
	/** The name as the receipt printed it. */
	printedAs: string;
	/** A promotion line: shown, but left out of the regular price. */
	promo: boolean;
	perHundred: number | null;
	quantity: number;
	unitPrice: number | null;
	weight: number | null;
	total: number;
	/** The recorded unit price, or total / quantity when only a total was recorded. */
	effectiveUnitPrice: number;
}

export interface MerchantPrice {
	merchant: string;
	purchaseCount: number;
	latestUnitPrice: number;
	averageUnitPrice: number;
	lastDate: string;
}

export interface PriceHistory {
	name: string;
	size: string | null;
	perBasis: string | null;
	printedAs: string[];
	/** Names this account folded into the product; each can be undone. */
	merged: string[];
	/** Oldest first. */
	points: PricePoint[];
	latestPerHundred: number | null;
	latest: number;
	average: number;
	min: number;
	max: number;
	/** Cheapest latest price first. */
	merchants: MerchantPrice[];
	/** Per shop, the last 3 (or 6) months against the same length before. */
	threeMonths: PriceChange[];
	sixMonths: PriceChange[];
}

/** Two product names that look like one: `name` would be folded into `into`. */
export interface ProductSuggestion {
	name: string;
	into: string;
}

/** One product at one shop: median price now against the period before. */
export interface PriceChange {
	name: string;
	shop: string;
	before: number;
	now: number;
	/** `0.08` for 8% dearer. */
	change: number;
}

export interface PriceTrends {
	months: number;
	/** Null until at least three products can be compared. */
	basket: { change: number; products: number; coverage: number } | null;
	compared: number;
	up: PriceChange[];
	down: PriceChange[];
	/** Changed too much to be believed; left out of the basket. */
	outliers: PriceChange[];
}

/** Totals over every matching transaction, not only the loaded page. */
export interface TransactionSummary {
	count: number;
	spent: number;
	received: number;
	/** Newest first. `month` is `YYYY-MM`. */
	months: { month: string; count: number; spent: number; received: number }[];
}

export interface Space {
	id: string;
	personal: boolean;
	name: string;
	/** Null for the personal space, which uses the account's currency. */
	currency: string | null;
	role: 'owner' | 'member';
	memberCount: number;
}

export interface SpaceMember {
	userId: string;
	name: string;
	role: 'owner' | 'member';
	joinedAt: string;
}

export interface SpaceDetail extends Space {
	members: SpaceMember[];
	/** Unused invites; only the owner sees them. */
	invites: { id: string; createdAt: string; expiresAt: string }[];
}

export interface InvitePreview {
	spaceId: string;
	name: string;
	invitedBy: string | null;
	alreadyMember: boolean;
}
