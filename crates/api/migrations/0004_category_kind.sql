-- A category is for spending or for income. A transaction's type follows its
-- category, and only spending categories take budgets, so "Salary" is no longer
-- offered as something to budget.
ALTER TABLE categories ADD COLUMN kind TEXT NOT NULL DEFAULT 'expense'
    CHECK (kind IN ('expense', 'income'));

-- The seeded Salary category (also used by the Flutter app) is income.
UPDATE categories SET kind = 'income' WHERE id = 'cat_salary';

-- Existing transactions follow their category. The web form never set a type,
-- so salary recorded before this migration was stored as spending.
UPDATE transactions SET type = 'income'
WHERE (user_id, category) IN (SELECT user_id, id FROM categories WHERE kind = 'income');
