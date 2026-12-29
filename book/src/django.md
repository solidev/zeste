# Answering as Django did: porting a Django application

This chapter is for one situation: you are replacing an existing Django
application with zeste, and its clients (a web front end, a mobile app,
other services) must not notice the change. They must get the same JSON
as before, and the existing database, with its data, must keep working
as Django left it.

By default, zeste answers in its own way. For example, it writes a date
and time with its time zone, and it lets the database's foreign keys
decide what a deletion does. A Django application often does otherwise.
The `django` feature of zeste, the module [`zeste::django`], gives you what
Django writes and zeste does not do by default:

- [local times](#local-times) without a zone, as Django writes them with
  `USE_TZ = False`;
- [geometries as EWKT](#geometries) text, as a plain DRF serializer
  writes them;
- [deletions](#deleting-as-django-did) that follow Django's `on_delete`
  rules, which live in Python and not in the database.

Other chapters cover the rest of what makes zeste answer like Django; they
are listed [at the end](#the-rest).

To start a port from the Django database itself, see
[Starting from a database](inspect.md).

## Turning it on

The module is behind a feature of the `zeste` crate (the crate
`zeste-django`, re-exported as `zeste::django`):

```toml
# app/Cargo.toml, or the crate that uses it
[dependencies]
zeste = { workspace = true, features = ["django"] }
```

## Local times {#local-times}

With `USE_TZ = False`, Django writes a `timestamp with time zone` column
as the *naive* local time of its `TIME_ZONE` setting: the time on a clock
in that zone, with no zone written. It adds the microseconds only when
there are some:

```json
{"created": "2023-01-09T13:52:00", "updated": "2024-03-10T18:37:54.144655"}
```

zeste writes a `Timestamp` with its zone (`Z`). To answer as Django did, you
set the zone once, when the application starts, and convert the field in
the serializer with `#[field(with = …)]`:

```rust
use zeste::db::jiff;

// once, at start: Django's TIME_ZONE (a name checked when the code compiles)
zeste::django::time::set_time_zone(jiff::tz::get!("Europe/Paris"));
```

```rust
// in a serializer
#[field(with = zeste::django::time::local)]
pub created: Option<zeste::django::time::LocalDateTime>,          // "2023-01-09T13:52:00"
```

`local` is for a column that is not null. For a nullable column, use
`local_opt`, and the field becomes an
`Option<Option<LocalDateTime>>`. Until `set_time_zone` is called, the
zone is UTC. Only the first call counts.

### Reading local times sent by clients

Since Django's clients receive local times, they also send local times
back. In an input, the type [`LocalDateTimeIn`](api:zeste::django::time::LocalDateTimeIn) reads them:

```rust
// in an input, for a nullable column
pub datestart: Option<Option<zeste::django::time::LocalDateTimeIn>>,
```

- A time without a zone (`2026-01-02T08:00:00`, or without the seconds,
  `2026-01-02T08:00`) is read as a local time of `TIME_ZONE`.
- A time with its zone (`…+01:00`, `…Z`) is read as that exact moment.
- In both cases, the column's `Timestamp` is written.
- Anything else is refused with DRF's message: `Datetime has wrong
  format. Use one of these formats instead: …`.

> **Coming from Django:** here zeste differs from Django on purpose.
> Django with `USE_TZ = False` loses the zone of a time sent with one: DRF
> turns it into the naive time of UTC, which the database then reads as a
> local time (an hour or two early in Paris). zeste keeps the moment that
> was sent.

## Geometries {#geometries}

A plain DRF serializer (without `rest_framework_gis`) writes a GeoDjango
geometry as GEOS's EWKT text: `SRID=4326;POINT (2.35 48)`. To send the
same text, convert the field with one of the [`zeste::django::ewkt`]
functions:

```rust
// in a serializer, for a nullable point column
#[field(with = zeste::django::ewkt::point_ewkt)]
pub position: Option<Option<String>>,                            // "SRID=4326;POINT (2.35 48)"
```

- `point_ewkt` writes a point.
- `shape_ewkt` does the same for a column of any shape (a polygon, a
  line…). A shape zeste cannot read is sent as `null`.
- `parse_point` reads a point that a client sends, as GeoDjango reads it:
  WKT (`POINT(-1.55 47.21)`) or EWKT with `SRID=4326`, longitude first.
  Another SRID is refused.

Numbers are written as short as they can be read back, as GEOS does. See
[Geography](geography.md) for zeste's own way of sending geometries.

## Deleting as Django did {#deleting-as-django-did}

In a Django database, the foreign keys do nothing (`NO ACTION`). The
`on_delete` rules (`CASCADE`, `SET_NULL`, `PROTECT`…) are in the Python
code: Django's *collector* finds the related rows and deletes or updates
them itself.

A port says so on each key, with `in_code`:

```rust
#[fk(Family, on_delete = cascade, in_code)]
pub family_id: FamilyId,
```

The database key stays as it is, and zeste's deletion does what Django's
collector did ([Models](models/foreign-keys.md)).

Some Django applications also write a `safe_delete` view: the deletion is
only tried, and the answer says what it would remove, unless the request
confirms it (`?doit=really`). zeste has it ready made, because a native
application has the same use for it:
[Tried first: `safe_delete`](inputs.md#tried-first-safe).

The tables that the port does not model still point to the ones it does,
and a deletion must cascade into them too. You give them to zeste as
[foreign tables](inputs.md#tables-no-model-describes).

### Getting the deletion rules from Django {#its-deletion-rules}

You do not copy the rules by hand: you ask Django for them. A script, run
in the application's Django shell, writes `rules.json`. It only reads.
The file has one key per line: `[table, column, target table, target
column, rule]`.

```bash
RULES_OUT=rules.json python manage.py shell < on_delete_rules.py
```

The script is
[`tools/django/on_delete_rules.py`](https://github.com/solidev/zeste/blob/main/tools/django/on_delete_rules.py)
in zeste's repository:

```python
# on_delete_rules.py: zeste's tools/django/on_delete_rules.py
import collections
import json
import os

from django.apps import apps

rules = []
for model in apps.get_models(include_auto_created=True):
    for field in model._meta.concrete_fields:
        if not (field.is_relation and (field.many_to_one or field.one_to_one)):
            continue
        rules.append(
            [
                model._meta.db_table,
                field.column,
                field.remote_field.model._meta.db_table,
                field.target_field.column,
                field.remote_field.on_delete.__name__,
            ]
        )

path = os.environ.get("RULES_OUT", "rules.json")
with open(path, "w") as out:
    out.write("[\n" + ",\n".join(json.dumps(rule) for rule in sorted(rules)) + "\n]\n")
print(len(rules), "keys:", dict(collections.Counter(rule[4] for rule in rules)), "->", path)
```

It covers every concrete foreign key and one-to-one key, including those
of the many-to-many link tables. Django's rules become zeste's:

| Django | zeste |
| --- | --- |
| `CASCADE` | `cascade` |
| `SET_NULL` | `set_null` |
| `PROTECT`, `RESTRICT` | `restrict` (a 409 answer, where Django raises an error) |
| `DO_NOTHING` | `no_action` (nothing is done) |
| `SET_DEFAULT`, `SET(..)` | no equivalent |

Keep `rules.json` in the port's repository, and run the script again when
the Django models change. Two commands use it:

- `zeste inspect --apply plan.toml --rules rules.json` writes the rules on
  the models' keys and on the foreign tables
  ([Starting from a database](inspect.md#deletion-rules-and-foreign-tables)).
- `zeste dbcheck --rules rules.json` says which keys of the application
  have another rule than the file's.

> **Coming from Django:** the `pre_delete` and `post_delete` signals are
> not sent for the rows that a deletion removes with it. Where they
> mattered, the port must do what they did by itself.

## The rest {#the-rest}

Other parts of zeste also answer as Django does, and are explained in
their own chapters:

- Case-insensitive lookups and searches are written as Django writes
  them on PostgreSQL (`UPPER(…) LIKE UPPER(…)`), not with `ILIKE`:
  [Filters](filters.md).
- The ids of a many-to-many field, as DRF's `PrimaryKeyRelatedField(many=True)`
  sends them: `#[m2m_ids(hop = …)]`, [Serializers](serializers.md).
- Django's `on_delete` rules, applied by zeste rather than by the
  database's keys: `#[fk(.., in_code)]`, [Models](models/index.md).
- The tokens the Django application already gave its users: zeste-auth's
  `verify_only`, [Signing in](signing-in.md).

## Reference

### `zeste::django::time`

| Item | What it is |
| --- | --- |
| [`set_time_zone(zone)`](api:zeste::django::time::set_time_zone) | Django's `TIME_ZONE`, set once at start; only the first call counts. UTC until then |
| `zeste::db::jiff::tz::get!` | a zone by its name (`jiff::tz::get!("Europe/Paris")`, after `use zeste::db::jiff;`): one that does not exist does not compile |
| [`LocalDateTime`](api:zeste::django::time::LocalDateTime) | a naive local time, sent as Django sends it (microseconds only when there are some) |
| [`local(moment)`](api:zeste::django::time::local) | for `#[field(with = …)]` on a column that is not null |
| [`local_opt(moment)`](api:zeste::django::time::local_opt) | the same for a nullable column; the field is an `Option<Option<LocalDateTime>>` |
| [`LocalDateTimeIn`](api:zeste::django::time::LocalDateTimeIn) | in an input: a local time without a zone, or an exact moment with its zone; [`LocalDateTimeIn::parse(text)`](api:zeste::django::time::LocalDateTimeIn::parse) reads one |

### `zeste::django::ewkt`

| Item | What it is |
| --- | --- |
| [`point_ewkt(point)`](api:zeste::django::ewkt::point_ewkt) | a point as GEOS's EWKT: `SRID=4326;POINT (2.35 48)` |
| [`shape_ewkt(shape)`](api:zeste::django::ewkt::shape_ewkt) | a shape of any kind as EWKT; `null` for a shape zeste cannot read |
| [`parse_point(text)`](api:zeste::django::ewkt::parse_point) | a point read from WKT or EWKT with `SRID=4326`, longitude first; another SRID is refused |

### Deleting

| Item | What it is |
| --- | --- |
| `#[fk(.., in_code)]` | the key's `on_delete` applied by zeste, as Django does, not by the database |
| `tools/django/on_delete_rules.py` | writes the rules file from the Django application |
| `zeste dbcheck --rules FILE` | the keys whose rule is not the file's |
