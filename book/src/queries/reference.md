# Reference

Every method of the query layer, in tables. The other pages of this
chapter explain them with examples; the links lead there.

## Django's QuerySet, in zeste {#django-to-zeste}

Every `QuerySet` method a Django developer reaches for, and where it is
in zeste. Each line links to the page that explains it.

| Django | zeste | Page |
| --- | --- | --- |
| `Station.objects.all()` | [`Query::<Station>::new()`](api:zeste::query::Query::new) | [Running](running.md) |
| `list(qs)`, `qs.first()`, `qs.count()` | [`db.all(&q)`](api:zeste::db::Db::all), [`db.first(&q)`](api:zeste::db::Db::first), [`db.count(&q)`](api:zeste::db::Db::count) | [Running](running.md) |
| `.filter(status="open", platforms__gte=4)` | [`.filter(Station::status().eq("open") & Station::platforms().ge(4))`](api:zeste::query::Query::filter) | [Conditions](conditions.md) |
| `Q(a) \| Q(b)`, `~Q(a)` | `a \| b`, `!a` | [Conditions](conditions.md) |
| `field__isnull=True` | [`.is_null()`](api:zeste::query::Path::is_null) | [Conditions](conditions.md#null) |
| `field__in=[…]` | [`.in_([…])`](api:zeste::query::Path::in_) | [Conditions](conditions.md#lists-of-values-in_) |
| `name__icontains="x"` | [`Station::name().icontains("x")`](api:zeste::query::Path::icontains) | [Lookups](lookups.md) |
| `services__contains=[…]` | [`Station::services().contains([…])`](api:zeste::query::Path::contains) | [Lookups](lookups.md#arrays) |
| `.filter(origin__city="Paris")` | [`.filter(Journey::origin().city().eq("Paris"))`](api:zeste::query::Query::filter) | [Relations](relations.md) |
| `.filter(stops__station=2)` | [`.filter(Journey::stops().any(\|s\| s.station_id().eq(2)))`](api:zeste::query::Prefix::any) | [Relations](relations.md#many-relations-exists) |
| `.exclude(…)` | [`.exclude(…)`](api:zeste::query::Query::exclude) | [Relations](relations.md#exclude-and-not) |
| `select_related("origin")` | nothing to write: the joins follow the paths | [Relations](relations.md) |
| `.distinct()` after a filter on a many relation | not needed: the filter is an `EXISTS` | [Relations](relations.md#many-relations-exists) |
| `.order_by("-name")`, `qs[40:60]` | [`.order_by([Station::name().desc()])`](api:zeste::query::Query::order_by), [`.offset(40).limit(20)`](api:zeste::query::Query::offset) | [Ordering](ordering.md) |
| `.values_list("code", "origin__city")` | [`.select((Journey::code(), Journey::origin().city()))`](api:zeste::query::Query::select) and [`db.rows`](api:zeste::db::Db::rows) | [Selecting](selecting.md) |
| `.values("code", "region__name")`, as a type | a struct that derives [`Row`](api:zeste::Row), [`.select(StationSheet::columns())`](api:zeste::query::Query::select) | [Rows of your own](rows.md) |
| `qs.iterator(chunk_size=2000)` | [`db.chunks(&q, 2000)`](api:zeste::db::Db::chunks), then [`chunks.next().await?`](api:zeste::db::Chunks::next) until `None`: in the key's order | [Running](running.md#large-reads-chunks) |
| `.only("id", "name")` | [`db.all_partial(&q, (Station::id(), Station::name()))`](api:zeste::db::Db::all_partial), a [`Partial<Station>`](api:zeste::db::Partial) | [Running](running.md#models-with-some-columns-only-all_partial) |
| `F("platforms") + 1` | `Station::platforms() + 1` | [Expressions](expressions.md) |
| `Coalesce(…)`, `Greatest`, `Least`, `NullIf`, `Concat`, `Now()`, `Func(…)` | [`func::coalesce((a, b))`](api:zeste::query::func::coalesce), [`func::greatest`](api:zeste::query::func::greatest), [`func::least`](api:zeste::query::func::least), [`func::null_if`](api:zeste::query::func::null_if), [`func::concat`](api:zeste::query::func::concat), [`func::now`](api:zeste::query::func::now), [`func::call`](api:zeste::query::func::call), [`func::call_with`](api:zeste::query::func::call_with); a `Func` subclass of your own: [`zeste::sql_function!`](api:zeste::sql_function!) | [Expressions](expressions.md) |
| `Case(When(…), default=…)` | [`func::case().when(c, v).default(d)`](api:zeste::query::func::case) | [Expressions](expressions.md#conditional-values-case) |
| `Cast("x", FloatField())` | [`.cast::<f64>()`](api:zeste::query::Path::cast) | [Expressions](expressions.md) |
| `__year=2030`, `ExtractMonth`, `TruncMonth`, `__date` | [`.year().eq(2030)`](api:zeste::query::Path::year), [`.month()`](api:zeste::query::Path::month), [`.trunc(Unit::Month)`](api:zeste::query::Path::trunc), [`.date()`](api:zeste::query::Path::date) | [Dates and times](dates.md) |
| `.annotate(n=Count("wagons"))` | [`Train::wagons().count()`](api:zeste::query::Prefix::count) in a `select`, a filter or an order | [Aggregates](aggregates.md) |
| `for t in trains.annotate(n=…)`: the objects and the value | [`db.rows(&trains.also(Train::wagons().count()))`](api:zeste::query::Query::also): a `Vec<(Train, i64)>` | [Selecting](selecting.md#also) |
| `Count("wagons", filter=Q(…))` | [`Train::wagons().filter(\|w\| …).count()`](api:zeste::query::Related::count) | [Aggregates](aggregates.md) |
| `Count("id", filter=Q(…))` of the query's rows | [`func::count().filter(cond)`](api:zeste::query::Aggregate::filter) | [Aggregates](aggregates.md#a-filter-on-the-query-s-aggregates) |
| `.aggregate(Sum("capacity"))` | [`.select(func::sum(Wagon::capacity()))`](api:zeste::query::func::sum) | [Aggregates](aggregates.md#over-the-whole-query) |
| `.values("journey").annotate(n=Count("id"))` | [`.group_by(Reservation::journey_id()).select((…, func::count()))`](api:zeste::query::Query::group_by) | [Aggregates](aggregates.md#grouped-queries-group_by-and-having) |
| `Exists(…)`, `OuterRef("pk")` | [`query.exists()`](api:zeste::query::Query::exists), [`Station::id().outer()`](api:zeste::query::Path::outer) | [Sub-queries](subqueries.md) |
| `Subquery(qs.values("x")[:1])` | [`query.limit(1).scalar(…)`](api:zeste::query::Query::scalar) | [Sub-queries](subqueries.md) |
| `prefetch_related("wagons")` | [`db.load_many(…)`](api:zeste::db::Db::load_many), [`db.load_one(…)`](api:zeste::db::Db::load_one), [`db.load_m2m(…)`](api:zeste::db::Db::load_m2m) | [Loading](loading.md) |
| `Model.objects.create(…)` | [`db.insert(&Insert::<M>::new().value(…))`](api:zeste::db::Db::insert) | [Writing](writing.md) |
| `.update(status="retired")` | [`db.execute(&Update::<M>::new().set(…).filter(…))`](api:zeste::db::Db::execute) | [Writing](writing.md) |
| `.delete()` | [`db.delete(&Delete::<M>::new().filter(…))`](api:zeste::db::Db::delete) | [Writing](writing.md) |
| `user.groups.add(g)`, `.remove(g)` | [`db.link(&USER_GROUPS, user, g)`](api:zeste::db::Db::link), [`db.unlink(…)`](api:zeste::db::Db::unlink) | [Writing](writing.md#links-of-a-many-to-many-relation) |
| `django-mptt`'s `get_descendants()` | `Region::subtree(id)` | [Trees](trees.md) |
| `.union(…)` | [`.union(…)`](api:zeste::query::Query::union), [`.union_all(…)`](api:zeste::query::Query::union_all) | [CTEs and unions](ctes-and-unions.md) |
| `transaction.atomic()` | [`db.begin()`](api:zeste::db::Db::begin) … [`tx.commit()`](api:zeste::db::Tx::commit); [`zeste::db::hooks::atomic(db, true, body)`](api:zeste::db::hooks::atomic) to join a transaction already open | [Transactions](transactions.md) |
| `.select_for_update()` | [`.for_update()`](api:zeste::query::Query::for_update) | [Transactions](transactions.md#locking-rows-for_update) |
| `.select_for_update(skip_locked=True)`, `nowait=True`; `select_for_share` | `.skip_locked()`, `.nowait()`, `.for_share()` | [Transactions](transactions.md#locking-rows-for_update) |
| `.order_by("region").distinct("region")` | [`.distinct_on(Station::region_id())`](api:zeste::query::Query::distinct_on) | [Ordering](ordering.md#distinct-on) |
| `Window(Rank(), partition_by=[F("region")], order_by=..)`, `RowNumber`, `Lag`, `Sum(..)` over a window | `func::rank().over(&Window::new().partition_by(..).order_by([..]))` | [Aggregates](aggregates.md#window) |
| nested `atomic()` | `begin()` on a transaction's `Db`: a savepoint | [Transactions](transactions.md#savepoints) |
| `Model.objects.raw(…)`, `cursor.execute(…)` | [`db.query_sql(…)`](api:zeste::db::Db::query_sql), [`db.execute_sql(…)`](api:zeste::db::Db::execute_sql) | [Raw SQL](raw-sql.md) |

## Conditions on a path

| Method | SQL | Django | Page |
| --- | --- | --- | --- |
| [`eq(v)`](api:zeste::query::Path::eq), [`ne(v)`](api:zeste::query::Path::ne) | `=`, `<>` | `exact`, `exclude(…)` | [Conditions](conditions.md) |
| [`lt`](api:zeste::query::Path::lt), [`le`](api:zeste::query::Path::le), [`gt`](api:zeste::query::Path::gt), [`ge`](api:zeste::query::Path::ge) | `<`, `<=`, `>`, `>=` | `lt`, `lte`, `gt`, `gte` | [Conditions](conditions.md) |
| [`distinct_from(v)`](api:zeste::query::Path::distinct_from), [`not_distinct_from(v)`](api:zeste::query::Path::not_distinct_from) | `IS DISTINCT FROM`, `IS NOT DISTINCT FROM` | | [Conditions](conditions.md#null) |
| [`in_(values)`](api:zeste::query::Path::in_) | `IN (…)`; one array, `= ANY($1)` (`CAST($1 AS bigint[])` for numbers), beyond 1,000 values; `FALSE` for an empty list | `in` | [Conditions](conditions.md#lists-of-values-in_) |
| [`in_sub(select)`](api:zeste::query::Path::in_sub) | `IN (SELECT …)` | `in` with a queryset | [Sub-queries](subqueries.md#a-list-in_sub) |
| [`is_null()`](api:zeste::query::Path::is_null), [`is_not_null()`](api:zeste::query::Path::is_not_null) | `IS NULL`, `IS NOT NULL` | `isnull` | [Conditions](conditions.md#null) |
| [`like(p)`](api:zeste::query::Path::like), [`ilike(p)`](api:zeste::query::Path::ilike) | `LIKE`, `ILIKE` | | [Lookups](lookups.md) |
| [`iexact(t)`](api:zeste::query::Path::iexact) | `upper(a) = upper(t)` | `iexact` | [Lookups](lookups.md) |
| [`icontains(t)`](api:zeste::query::Path::icontains), [`istartswith(t)`](api:zeste::query::Path::istartswith) | `upper(a) LIKE upper('%t%')`, `… 't%'` | `icontains`, `istartswith` | [Lookups](lookups.md) |
| [`contains(values)`](api:zeste::query::Path::contains) on an array | `@>`; on an array of choices, the values are its choices | `ArrayField`'s `contains` | [Lookups](lookups.md#arrays) |
| [`overlaps(values)`](api:zeste::query::Path::overlaps) on an array | `&&`; on an array of choices, the values are its choices | `overlap` | [Lookups](lookups.md#arrays) |
| a key of a `Json<T>` (`Provider::stats().billitems_6m()`): an expression of its type | `CAST("stats" ->> 'billitems_6m' AS bigint)` | `stats__billitems_6m` | [Lookups](lookups.md#json) |
| [`contains(items)`](api:zeste::query::JsonList::contains), [`overlaps(items)`](api:zeste::query::JsonList::overlaps) on a JSON list | `"stats" @> $1` at the root, `OR`-ed | `__contains=[…]` | [Lookups](lookups.md#json) |
| [`get(k)`](api:zeste::query::JsonMap::get), [`has_key(k)`](api:zeste::query::JsonMap::has_key) on a JSON map; [`has_key(k)`](api:zeste::query::JsonAny::has_key), [`has_any_key(ks)`](api:zeste::query::JsonAny::has_any_key) on any JSON | `-> $1`, `? $1`, `?\| $1` | `gammes__1G`, `has_key`, `has_any_keys` | [Lookups](lookups.md#json) |
| [`rel.any(\|r\| cond)`](api:zeste::query::Prefix::any) on a many relation | `EXISTS (…)` | `rel__…` | [Relations](relations.md#many-relations-exists) |
| geographic conditions | | GeoDjango | [Geography](../geography.md) |

Conditions combine with `&`, `|` and `!`; [`Cond::Const(true)`](api:zeste::query::Cond::Const) and
[`Cond::Const(false)`](api:zeste::query::Cond::Const) always and never match.

### What a column compares with: `Operand` and `Compared`

**The rule**: a column compares with a value or a column **of its
kind**. Numbers are lenient about their width, keys and choices are
strict. The compiler checks it: a comparison that makes no sense does
not build.

A column's path, a [`Path<T>`](api:zeste::query::Path), has the type of
its field. With `Station::platforms()`, an `integer` column (a
`Path<i32>`), and
`Station::id()`, the station's typed key (`StationId`):

| Code | Builds | Why |
| --- | --- | --- |
| `Station::platforms().eq(3)`, `.eq(n)` with `n: i64` | yes | a number of any width; sent as a `bigint` parameter, `CAST($1 AS bigint)` |
| `Station::platforms().gt(Station::id().raw())` | yes | a column of another integer width (`integer` and `bigint`), in a comparison |
| `Station::platforms() + n`, `func::coalesce((Station::platforms(), 0))` | yes | arithmetic and functions with a value |
| `Station::platforms() + Station::id().raw()` | **no** | arithmetic and functions take columns of **one** type: `i32` and `i64` columns do not mix there (write `.raw()` on both sides, or compare instead) |
| `Station::platforms().eq("3")` | **no** | *a `i32` column cannot be compared with `&str`* |
| `Station::id().eq(3)`, `.eq(StationId::new(3))` | yes | a typed key takes a raw key or a key of its table |
| `Station::id().eq(RegionId::new(3))` | **no** | a key of another table |

A column of choices (an enum) compares with its variants only.

**The two traits behind it.** You do not name them in ordinary code;
they are the types of the arguments, and the compiler's errors speak of
them:

- [`Operand<T>`](api:zeste::query::Operand): *a value of type `T`*: a
  literal, a column or an expression of type `T`, and a number literal
  of any width. Arithmetic (`+`, `-`, `*`, `/`), the functions
  (`func::coalesce`, `sum`…) and an update's values take one.
- [`Compared<T>`](api:zeste::query::Compared): *what a column of type
  `T` compares with*: every `Operand<T>`, plus a column or an expression
  of another width of the same kind (`i16`, `i32`, `i64`; `f32`, `f64`),
  plus, for a typed key, a raw key. `eq`, `ne`, `lt`, `le`, `gt`, `ge`
  and `distinct_from` take one.

`Compared` is wider than `Operand` on purpose: in a comparison the
database converts the widths, and the result is a yes or a no. A
function's result has a type, and two columns of different widths would
leave it unknown. [`.raw()`](api:zeste::query::Path::raw) turns a typed
key's column into its `bigint` ([Primary
keys](../models/primary-keys.md#typed-keys)).

### What may be null: `Path<T, N>`

A path's second parameter says whether its value may be missing, and is
set by the model: `NotNull` (the default, `Path<T>`), [`Null`](api:zeste::query::Null) (a nullable
column, a nullable key on the way, an aggregate, a sub-query), [`Many`](api:zeste::query::Many) (a
relation to many on the way). A `Path<T, Null>` is selected as an
`Option<T>`; `T` stays the column's type, so it compares and computes
as one. `is_null` and `is_not_null` are refused on `Many`. The same for
[`Typed<T, N>`](api:zeste::query::Typed). [`.nullable()`](api:zeste::query::Path::nullable) turns a path or an expression into a `Null`
one, for a helper that takes nullable columns.

## Expressions

| On | Method | Gives |
| --- | --- | --- |
| a path | [`.expr()`](api:zeste::query::Path::expr) | the path as an expression |
| a path | [`.outer()`](api:zeste::query::Path::outer) | the column of the enclosing query, needed when both are on one table ([Sub-queries](subqueries.md#without-outer)) |
| a path or expression | [`.asc()`](api:zeste::query::Path::asc), [`.desc()`](api:zeste::query::Path::desc) | an order item |
| an order item | [`.nulls_last()`](api:zeste::query::OrderItem::nulls_last), [`.nulls_first()`](api:zeste::query::OrderItem::nulls_first) | its nulls placed, `NULLS LAST` or `FIRST` |
| a path or expression | [`.as_("name")`](api:zeste::query::Path::as_) | a named selected value |
| an expression | [`.wrap::<U>("…{}…")`](api:zeste::query::Typed::wrap) | an SQL template ([Expressions](expressions.md#sql-templates-wrap)) |
| a number | `+`, `-`, `*`, `/`, unary `-` | arithmetic |
| a path or expression | [`.cast::<U>()`](api:zeste::query::Path::cast) | `CAST(… AS <U>)` |
| a text | [`.upper()`](api:zeste::query::Path::upper), [`.lower()`](api:zeste::query::Path::lower), [`.length()`](api:zeste::query::Path::length), [`.trim()`](api:zeste::query::Path::trim), [`.substr(f, n)`](api:zeste::query::Path::substr), [`.replace(a, b)`](api:zeste::query::Path::replace), [`.left(n)`](api:zeste::query::Path::left), [`.right(n)`](api:zeste::query::Path::right), [`.unaccent()`](api:zeste::query::Path::unaccent) | `upper(…)`, `lower(…)`… |
| a number | [`.abs()`](api:zeste::query::Path::abs), [`.round()`](api:zeste::query::Path::round), [`.ceil()`](api:zeste::query::Path::ceil), [`.floor()`](api:zeste::query::Path::floor) | of the number's type |
| a date or a moment | [`.year()`](api:zeste::query::Path::year) … [`.week_day()`](api:zeste::query::Path::week_day), [`.trunc(unit)`](api:zeste::query::Path::trunc), [`.in_zone(tz)`](api:zeste::query::Path::in_zone), [`.date()`](api:zeste::query::Path::date), [`.time()`](api:zeste::query::Path::time) | [Dates and times](dates.md) |
| moments, times, intervals, dates | `-`, `+` an interval or days, [`.epoch()`](api:zeste::query::Path::epoch) | [Dates and times](dates.md#arithmetic) |
| a text array | [`.as_text()`](api:zeste::query::Path::as_text) | `CAST(… AS text)` |
| JSON | a key of a `Json<T>`, of its type; on any JSON, [`.json_text(k)`](api:zeste::query::JsonAny::json_text), [`.text()`](api:zeste::query::JsonAny::text) | `CAST(… ->> 'k' AS …)`; `->> $1`, the key a parameter |
| a `bigint` path, a typed key's path | [`.array_agg()`](api:zeste::query::Path::array_agg) | `ARRAY_AGG(… ORDER BY …)` in a grouped query, read as `Vec<i64>`, `Vec<StationId>` |
| a typed key's path | [`.raw()`](api:zeste::query::Path::raw) | the column as its raw key (`Path<i64>`) |
| — | [`func::coalesce((a, b))`](api:zeste::query::func::coalesce), [`func::case()`](api:zeste::query::func::case), [`func::now()`](api:zeste::query::func::now), [`func::value::<T>(v)`](api:zeste::query::func::value), [`func::int(n)`](api:zeste::query::func::int), [`func::text(s)`](api:zeste::query::func::text), [`func::call::<T, A>(name, arg)`](api:zeste::query::func::call) | SQL functions and constants |

## Aggregates

| Over | Methods | Page |
| --- | --- | --- |
| a many relation, per row | [`rel().count()`](api:zeste::query::Prefix::count); `rel().rows()` or `rel().filter(\|r\| …)`, then [`.count()`](api:zeste::query::Related::count), [`.sum(\|r\| …)`](api:zeste::query::Related::sum), [`.avg`](api:zeste::query::Related::avg), [`.min`](api:zeste::query::Related::min), [`.max`](api:zeste::query::Related::max), [`.std_dev`](api:zeste::query::Related::std_dev), [`.std_dev_sample`](api:zeste::query::Related::std_dev_sample); [`.grouped()`](api:zeste::query::Related::grouped) | [Aggregates](aggregates.md) |
| the whole query | [`func::count()`](api:zeste::query::func::count), [`func::sum(x)`](api:zeste::query::func::sum), [`func::avg`](api:zeste::query::func::avg), [`func::min`](api:zeste::query::func::min), [`func::max`](api:zeste::query::func::max), [`func::std_dev`](api:zeste::query::func::std_dev) | [Aggregates](aggregates.md#over-the-whole-query) |
| groups | [`group_by(keys)`](api:zeste::query::Query::group_by), [`having(cond)`](api:zeste::query::Query::having), with [`func::…`](api:zeste::query::func) and [`.array_agg()`](api:zeste::query::Path::array_agg) | [Aggregates](aggregates.md#grouped-queries-group_by-and-having) |

| Aggregate | Read as | With no rows |
| --- | --- | --- |
| count | `i64` | `0` |
| sum | `Option<i64>` (integers), `Option<f64>` (floats) | `None` |
| avg, std_dev, std_dev_sample | `Option<f64>`, cast to `double precision` | `None` |
| min, max | `Option<T>`, `T` the column's type | `None` |

## Methods of `Query<M>`

| Method | What it does |
| --- | --- |
| [`Query::new()`](api:zeste::query::Query::new) | every row; not for a [scoped model](../models/scopes.md#scoped-models) |
| [`Query::all()`](api:zeste::query::Query::all) | every row, said explicitly: also for a scoped model |
| [`filter(cond)`](api:zeste::query::Query::filter) | keeps the rows that match; successive calls combine with `AND` |
| [`exclude(cond)`](api:zeste::query::Query::exclude) | keeps the rows where `cond` is false or unknown ([Relations](relations.md#exclude-and-not)) |
| [`order_by(items)`](api:zeste::query::Query::order_by), [`reorder(items)`](api:zeste::query::Query::reorder) | adds to the order; replaces it ([Ordering](ordering.md)) |
| [`limit(n)`](api:zeste::query::Query::limit), [`offset(n)`](api:zeste::query::Query::offset) | the page |
| [`found_first()`](api:zeste::query::Query::found_first) | the page's rows found by the filters first, then sorted ([a filter that keeps few rows](../pagination.md#walk)) |
| [`select(columns)`](api:zeste::query::Query::select) | what is read: a path, an expression, a tuple of up to twelve, or a `Row`'s `columns()`; the query becomes a [`Query<M, (…)>`](api:zeste::query::Query) (or `Query<M, StationSheet>`) whose rows are held to the columns ([Selecting](selecting.md)) |
| [`also(columns)`](api:zeste::query::Query::also) | the model and these values beside it: rows of `(M, value)`, or `(M, (a, b))` ([Selecting](selecting.md#also)) |
| [`extra(EXTRA, value)`](api:zeste::query::Query::extra) | a value beside the model's columns; [`const EXTRA: Extra<T> = Extra::new("name")`](api:zeste::query::Extra::new), read with [`EXTRA.value()`](api:zeste::query::Extra::value), a union of branches with [`EXTRA.union([...])`](api:zeste::query::Extra::union) ([CTEs and unions](ctes-and-unions.md#telling-the-branches-apart-extra)) |
| [`group_by(keys)`](api:zeste::query::Query::group_by), [`having(cond)`](api:zeste::query::Query::having) | a grouped query |
| [`union(q)`](api:zeste::query::Query::union), [`union_all(q)`](api:zeste::query::Query::union_all) | the rows of both queries: two queries of the model's rows give a query of the model; two that select the same columns (of any models) give a [`Union<Out>`](api:zeste::query::Union), read as `Out`, with `union`, `union_all`, `filter`, `order_by`, `limit`, `offset`, and `c()` for a row's columns ([Unions](ctes-and-unions.md#unions)) |
| [`with(&cte)`](api:zeste::query::Query::with), [`join_cte(&cte.r(), on)`](api:zeste::query::Query::join_cte) | a CTE, and a join to it ([CTEs](ctes-and-unions.md)) |
| [`with_tree(&tree)`](api:zeste::query::Query::with_tree) | a tree walk, joined ([Trees](trees.md#the-whole-tree-in-order-tree)) |
| [`for_update()`](api:zeste::query::Query::for_update) | locks the rows read ([Transactions](transactions.md#locking-rows-for_update)); `for_share()`, `skip_locked()`, `nowait()` |
| [`distinct_on(keys)`](api:zeste::query::Query::distinct_on) | one row per value of the keys ([Ordering](ordering.md#distinct-on)) |
| [`exists()`](api:zeste::query::Query::exists) | the query as a condition ([Sub-queries](subqueries.md)) |
| [`scalar(value)`](api:zeste::query::Query::scalar), [`scalar_count()`](api:zeste::query::Query::scalar_count) | the query as a value |
| [`into_select()`](api:zeste::query::Query::into_select) | the select, for `db.rows`; its rows are held to the columns. [`.unchecked()`](api:zeste::query::Selected::unchecked) gives a plain [`Select`](api:zeste::query::Select), read as the code says |
| [`count()`](api:zeste::query::Query::count) | the `Select` of `COUNT(*)`, without order or page; for a grouped query, of the groups |
| [`only(&columns)`](api:zeste::query::Query::only) | the `Select` of some columns only (what `all_partial` sends) |
| [`to_sql()`](api:zeste::query::Query::to_sql) | the SQL and its parameters, without running it |

## Methods of `Db`

| Method | Answers | Page |
| --- | --- | --- |
| [`all(&query)`](api:zeste::db::Db::all) | `Vec<M>` | [Running](running.md) |
| [`all_partial(&query, (paths…))`](api:zeste::db::Db::all_partial) | `Vec<Partial<M>>`: these columns and the key; [`change`](api:zeste::db::Partial::change), [`update(&db, &columns)`](api:zeste::db::Partial::update), [`complete(&db)`](api:zeste::db::Partial::complete) | [Running](running.md#models-with-some-columns-only-all_partial) |
| `all_partial_named(&query, &["name"])` | the same, the columns by name | [Running](running.md#models-with-some-columns-only-all_partial) |
| [`first(&query)`](api:zeste::db::Db::first) | `Option<M>`: the query's order, else by the key; `LIMIT 1` | [Running](running.md) |
| [`last(&query)`](api:zeste::db::Db::last) | `Option<M>`: the query's order reversed, else by the key descending | [Running](running.md#the-last-row-the-latest-and-the-earliest) |
| [`latest(&query, \|m\| path)`](api:zeste::db::Db::latest), [`earliest(…)`](api:zeste::db::Db::earliest) | `Option<M>`: ordered by the path (a tuple of paths), nulls last | [Running](running.md#the-last-row-the-latest-and-the-earliest) |
| [`count(&query)`](api:zeste::db::Db::count) | `i64`, without order or page | [Running](running.md) |
| [`rows(&query)`](api:zeste::db::Db::rows) | `Vec<Out>`, the rows of a query that selected columns, inferred (`T`, or `Option<T>` for a value that may be null) | [Selecting](selecting.md) |
| [`rows(&query)`](api:zeste::db::Db::rows) | `Vec<R>`, `R` the tuple or the `Row` the query's columns give, not written; after `into_select()`, written and held to the columns; any [`FromRow`](api:zeste::db::FromRow) for an unchecked `Select` | [Selecting](selecting.md) |
| [`insert(&insert)`](api:zeste::db::Db::insert) | `M`, as stored | [Writing](writing.md) |
| [`insert_keyed(&insert)`](api:zeste::db::Db::insert_keyed) | `(KeyOf<M>, M)`: the new key, as the model holds it, and the row | [Writing](writing.md) |
| [`execute(&update)`](api:zeste::db::Db::execute) | `u64`, rows changed | [Writing](writing.md) |
| [`delete(&delete)`](api:zeste::db::Db::delete) | `u64`, rows deleted | [Writing](writing.md) |
| [`get_or_create(&object, by)`](api:zeste::db::Db::get_or_create) | `(M, bool)`: the row found, or created; `true` when created | [Writing](writing.md#creating-or-updating-one-object) |
| [`update_or_create(&object, by, &columns)`](api:zeste::db::Db::update_or_create) | `(M, bool)`: the row updated, or created | [Writing](writing.md#creating-or-updating-one-object) |
| [`bulk_create(&objects)`](api:zeste::db::Db::bulk_create) | `Vec<M>`, as stored, in order | [Writing](writing.md#writing-many-rows) |
| [`bulk_create_with(&objects, conflicts)`](api:zeste::db::Db::bulk_create_with) | `Vec<M>`: [`Conflicts`](api:zeste::query::Conflicts) `ignore()` or `update(unique, &columns)` | [Writing](writing.md#writing-many-rows) |
| [`bulk_update(&objects, &columns)`](api:zeste::db::Db::bulk_update) | `u64`, rows changed | [Writing](writing.md#writing-many-rows) |
| [`bulk_restore(&objects)`](api:zeste::db::Db::bulk_restore) | `u64`, rows written as they are: keys and dates kept | [Writing](writing.md#rows-as-they-are) |
| [`load_one(query, keys)`](api:zeste::db::Db::load_one) | `HashMap<KeyOf<M>, M>` (`HashMap<TrainId, Train>`); the keys typed or raw, never another table's (here and below) | [Loading](loading.md) |
| [`load_many(query, key, keys)`](api:zeste::db::Db::load_many) | `HashMap<K, Vec<M>>`, `K` the type of the `key` column | [Loading](loading.md) |
| [`load_m2m(query, &link, keys)`](api:zeste::db::Db::load_m2m) | `HashMap<KeyOf<A>, Vec<M>>`; `link` a [`Link<A, M>`](api:zeste::query::Link) | [Loading](loading.md) |
| [`load_m2m_ids(&link, keys, link_order)`](api:zeste::db::Db::load_m2m_ids), [`load_m2m_ids_in(query, &link, keys)`](api:zeste::db::Db::load_m2m_ids_in) | `HashMap<KeyOf<A>, Vec<KeyOf<B>>>` | [Loading](loading.md) |
| [`link(&link, from, to)`](api:zeste::db::Db::link), [`unlink(&link, from, to)`](api:zeste::db::Db::unlink) | `bool`: whether a link was added, removed; `from` and `to` the two models' keys, typed or raw | [Writing](writing.md#links-of-a-many-to-many-relation) |
| [`begin()`](api:zeste::db::Db::begin) | [`Tx`](api:zeste::db::Tx): [`tx.db()`](api:zeste::db::Tx::db), [`tx.commit()`](api:zeste::db::Tx::commit), [`tx.rollback()`](api:zeste::db::Tx::rollback) | [Transactions](transactions.md) |
| [`in_transaction()`](api:zeste::db::Db::in_transaction) | `bool` | [Transactions](transactions.md) |
| [`pool_status()`](api:zeste::db::Db::pool_status) | the pool's connections: open, idle, the most it may hold, and the requests that wait; `None` for a transaction | [Limits](../limits.md) |
| [`query_sql(sql, &params)`](api:zeste::db::Db::query_sql) | `Vec<R>` | [Raw SQL](raw-sql.md) |
| [`execute_sql(sql, &params)`](api:zeste::db::Db::execute_sql) | `u64` | [Raw SQL](raw-sql.md) |
| [`batch_execute(sql)`](api:zeste::db::Db::batch_execute) | `()`: several statements, no parameters | [Raw SQL](raw-sql.md) |

## `#[derive(Row)]` {#derive-row}

| Attribute | Says |
| --- | --- |
| `#[row(of = Model)]`, on the struct | the model whose queries it reads; required. `columns()` is selected on a query of that model only |
| `#[row(cte)]`, on the struct, instead of `of` | a row without a model: its columns are given, `Row::columns((…))`, each held to its field; no `from`, `expr`, `nested` nor `name`, no `Serialize` ([CTEs](ctes-and-unions.md#a-recursive-cte-cterecursive_of)) |
| a field without attribute | the model's column of the field's name |
| `#[row(from = a.b)]` | a path from the model: `Model::a().b()` |
| `#[row(expr = …)]` | an expression of a known type, from the model's root (`Model::rel().count()`) or as a closure on its path (`\|m\| m.rel().count()`) |
| `#[row(nested = a.b)]` | another row of the model at the end of relations to one, read in the same query; an `Option` of it behind a nullable key. A row with an `expr` from its model's root cannot be nested ([Rows inside a row](rows.md#nested-rows)) |
| `#[row(skip)]` | not read: the field's `Default`, set by the code after |
| `#[row(hidden)]` | read, but neither sent nor in the schema (a key to group by); not with `skip` nor `name` ([Read, not sent](rows.md#hidden)) |
| `#[row(name = "…")]` | the field's name on the wire |

What it writes: `columns()`, `FromRow` (in the fields' order),
`Serialize` (keys with their model's prefix, `hidden` fields left out)
and [`JsonSchema`](api:trait@zeste::JsonSchema) (every field sent required; a field's doc comment, or its column's, as its
description). See [Rows of your own](rows.md). And, for every
row, `{Row}Columns`, its columns read from a CTE (`cte.c()`).

## Statements

| Builder | Methods |
| --- | --- |
| [`Insert::<M>::new()`](api:zeste::query::Insert::new) | [`value(path, v)`](api:zeste::query::Insert::value), a literal; [`sets("col")`](api:zeste::query::Insert::sets), [`literal("col")`](api:zeste::query::Insert::literal); [`to_sql()`](api:zeste::query::Insert::to_sql) |
| [`Update::<M>::new()`](api:zeste::query::Update::new) | [`set(path, v)`](api:zeste::query::Update::set), [`filter(cond)`](api:zeste::query::Update::filter) (through relations too), [`to_sql()`](api:zeste::query::Update::to_sql); [`sets("col")`](api:zeste::query::Update::sets), [`literal("col")`](api:zeste::query::Update::literal), [`without("col")`](api:zeste::query::Update::without), [`is_empty()`](api:zeste::query::Update::is_empty); refused without a filter |
| [`Delete::<M>::new()`](api:zeste::query::Delete::new) | [`filter(cond)`](api:zeste::query::Delete::filter) (through relations too), [`to_sql()`](api:zeste::query::Delete::to_sql); refused without a filter |

A refusal of the database is an [`Error::Database`](api:zeste::db::Error::Database); [`error.constraint()`](api:zeste::db::Error::constraint) answers [`Some((Constraint::Unique, name))`](api:zeste::db::Constraint::Unique) (or `ForeignKey`, `NotNull`, `Check`), [`error.sql_state()`](api:zeste::db::Error::sql_state) its code and message, [`error.is_timeout()`](api:zeste::db::Error::is_timeout) whether it passed its limit of time ([`db.within(limit)`](api:zeste::db::Db::within)).

## CTEs

| Function | What it is |
| --- | --- |
| [`Cte::of(name, query)`](api:zeste::query::Cte::of) | `WITH name(fields) AS (query)`: a [`Cte<R>`](api:zeste::query::Cte), the query having selected a row's columns (`R::columns()`) |
| [`Cte::recursive_of(name, base, \|cte\| step)`](api:zeste::query::Cte::recursive_of) | `WITH RECURSIVE`, base and step selecting a row's columns |
| [`cte.c()`](api:zeste::query::Cte::c), [`cte.r().c()`](api:zeste::query::CteRef::c) | the columns of a `Cte<R>`, one method per field, typed by it |
| [`cte.values(\|c\| c.field())`](api:zeste::query::Cte::values) | `SELECT field FROM cte`, for `in_sub` |
| [`cte.rows()`](api:zeste::query::Cte::rows) | the CTE's rows, read as `R` |
| [`cte.r().alias("b")`](api:zeste::query::CteRef::alias) | a second read of the CTE, under another name |
| [`Cte::new(name, &columns, query)`](api:zeste::query::Cte::new) | `WITH name(columns) AS (query)`, its columns named by text and not checked: for what a row cannot say |
| [`Cte::recursive(name, &columns, base, \|cte\| step)`](api:zeste::query::Cte::recursive) | `WITH RECURSIVE … (base UNION ALL step)` |
| [`cte.r()`](api:zeste::query::Cte::r) | a reference, to join: [`join_cte(&cte.r(), on)`](api:zeste::query::Query::join_cte) |
| [`cte.col::<T>("c")`](api:zeste::query::Cte::col) | a column of a `Cte::new`'s, as an expression; its name and type are not checked before the query runs. Refused on a typed CTE (`Cte::of`, a walk): `c()` |
| [`cte.select("c")`](api:zeste::query::Cte::select) | `SELECT c FROM cte`, for `in_sub`, on a `Cte::new`'s only; a typed CTE has `values` |

## Tree functions of a model

| Function | What it is |
| --- | --- |
| `subtree(start)`, `subtree_where(cond)` | keys for `in_sub`: the rows and below; options `without_self`, `include_self(bool)`, `max_down`, `down_to_level`, `at_level`, `stop_at`; `with_start()`, `(start, key)` pairs of the model's keys; `ctes(name)`, the walk as a `Cte<Descent<M>>` and the CTEs to declare before it |
| `ancestry(start)`, `ancestry_where(cond)` | keys for `in_sub`: the rows and above; options `without_self`, `include_self(bool)`, `max_up`, `up_to_level`, `at_level`; `with_start()`; `ctes(name)`, a `Cte<Ascent<M>>` |
| `paths(&db, ids, column)` | for each row, its ancestors from the root, with a column of each |
| `tree(order)`, `tree_by_text(order)` | a [`Tree<M>`](api:zeste::query::Tree): every row with `depth()`, `path()`, `key()` (the model's keys), `ordering::<T>()` (its type claimed); ordered by `asc()`, `desc()` |
| `descendants(id)`, `descendants_of(ids)` | the walk down as a `Cte<Descent<M>>`: `c().start()`, `key()`, `depth()`, `level()`; its rows `Descent { start, key, depth, level }` |
| `ancestors_of(ids)` | the walk up as a `Cte<Ascent<M>>`: `c().start()`, `key()`, `parent()`, `height()`; its rows `Ascent { start, key, parent, height }` |

## Not available

These Django features have no equivalent yet. Write them in
[raw SQL](raw-sql.md) when you need them:

| Django | Note |
| --- | --- |
| `contains`, `startswith`, `endswith` (case-sensitive) | `like` with `like_escape` ([Lookups](lookups.md)) |
| `__regex` | a [template](expressions.md#sql-templates-wrap) |
| `UUIDField` columns | [Fields](../models/fields.md#what-is-not-supported) |
