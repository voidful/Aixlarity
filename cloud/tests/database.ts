import { readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';

// Exercise real constraints, returning clauses and cascades in SQLite.
// The integration run also checks these statements on local workerd.
export function database(): D1Database {
  const db = new DatabaseSync(':memory:');
  db.exec(readFileSync(new URL('../migrations/0001_mobile.sql', import.meta.url), 'utf8'));
  db.exec(readFileSync(new URL('../migrations/0002_goal_inbox.sql', import.meta.url), 'utf8'));
  function prepare(sql: string) {
    const stmt = db.prepare(sql);
    function bound(...args: (number | string | null)[]) {
      const all = async () => {
        const results = stmt.all(...args);
        const changes = db.prepare('SELECT changes() AS n').get()?.n;
        return { results, success: true, meta: { changes } };
      };
      return {
        bind: bound,
        first: async (name?: string) => {
          const r = stmt.get(...args);
          return name ? (r?.[name] ?? null) : (r ?? null);
        },
        all,
        run: all,
        _run: () => stmt.all(...args),
      };
    }
    return bound();
  }
  return {
    prepare,
    batch: async (queries: ReturnType<typeof prepare>[]) => {
      db.exec('BEGIN');
      try {
        const r = queries.map((q) => ({
          results: q._run(),
          success: true,
          meta: { changes: db.prepare('SELECT changes() AS n').get()?.n },
        }));
        db.exec('COMMIT');
        return r;
      } catch (e) {
        db.exec('ROLLBACK');
        throw e;
      }
    },
  } as unknown as D1Database;
}
