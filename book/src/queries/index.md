# Queries

A *query* reads rows of a model's table. It is zeste's `QuerySet`: you
build it with `filter`, `exclude`, `order_by` and the like, you pass it
around, you complete it, and then a [`Db`](api:zeste::db::Db) runs it.

This chapter is the longest of the book, because queries are where most
of an application's logic lives. It is cut into sections, from the
everyday to the advanced. Every example on these pages was run on the
sample's data, and the SQL shown is the SQL zeste sent.

| Page | What it covers | In Django |
| --- | --- | --- |
| [A first query](first-query.md) | one query from the code to the SQL; queries as values; typed paths; what differs from Django | |
| [Running a query](running.md) | `db.all`, `first`, `count`, `rows`; what comes back | evaluating a `QuerySet`, `get()`, `first()`, `count()` |
| [Conditions](conditions.md) | paths, comparisons, `NULL`, lists, `&` `\|` `!` | `filter(field=…)`, field lookups, `Q` |
| [Lookups on texts, arrays and JSON](lookups.md) | case-insensitive searches, `LIKE`, arrays, JSON keys | `iexact`, `icontains`, `ArrayField`, `JSONField` lookups |
| [Following relations](relations.md) | foreign keys, joins, many relations, `EXISTS`, `exclude` | `origin__city=…`, `stops__station=…`, `exclude()` |
| [Ordering and pages](ordering.md) | `order_by`, `reorder`, `limit`, `offset` | `order_by()`, slicing |
| [Choosing the columns](selecting.md) | `select`, tuples, `all_partial`, extra values | `values_list()`, `only()` |
| [Rows of your own](rows.md) | [`#[derive(Row)]`](api:zeste::Row): named, typed rows, nested rows, rows as answers | `values()` |
| [Expressions](expressions.md) | arithmetic, SQL functions, conditional values, constants, templates | `F()`, `Func`, `Value`, `Coalesce`, `Case` |
| [Dates and times](dates.md) | parts of dates, truncations, time zones, intervals | `__year`, `ExtractMonth`, `TruncMonth`, `DurationField` |
| [Aggregates](aggregates.md) | counts and sums per row, over a query, grouped | `annotate(Count(…))`, `aggregate()`, `values().annotate()` |
| [Sub-queries](subqueries.md) | `EXISTS`, correlated values, `IN (SELECT …)` | `Exists`, `Subquery`, `OuterRef` |
| [Loading related rows](loading.md) | the relations of a page, one query each | `prefetch_related()` |
| [Writing rows](writing.md) | [`Insert`](api:zeste::query::Insert), [`Update`](api:zeste::query::Update), [`Delete`](api:zeste::query::Delete), links | `create()`, `update()`, `delete()`, `add()` |
| [Replacing a table while it is read](replacing.md) | a new table built beside, `Db::connect_with_schema`, the swap | SQL in a management command |
| [Trees](trees.md) | recursive walks: subtrees, ancestors, paths | `django-mptt`, `django-treebeard` |
| [CTEs and unions](ctes-and-unions.md) | `WITH`, `WITH RECURSIVE`, `UNION` | `union()` |
| [Transactions and locks](transactions.md) | `begin`, `commit`, `for_update` | `atomic()`, `select_for_update()` |
| [Raw SQL](raw-sql.md) | when the query layer is not the right tool | `raw()`, `cursor.execute()` |
| [Reference](reference.md) | every method, in tables | |

The examples use the models of the [railway](../sample.md) and its seed
data (`sample/seed.sql`): six stations in five regions, three trains,
four journeys, five reservations. When a result is shown, it is what
that data gives.

**Start with [A first query](first-query.md)**: it holds the ideas the
other pages take for granted. If you look for the zeste way of a Django
method, the [Reference](reference.md#django-to-zeste) maps every
`QuerySet` method to its page.
