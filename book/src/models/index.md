# Models

A *model* describes one table of the database: its columns, its keys, its
relations to other tables, its indexes and its constraints. It is what a
Django model class is: `class Train(models.Model)`, its fields and its
`Meta`. In zeste, a model is a plain Rust struct with [`#[derive(Model)]`](api:derive@zeste::Model).

Everything else is built on the models. [Queries](../queries/index.md) are
written with their columns, [migrations](../migrations.md) are computed
from them, and [resources](../resources.md) serve them over HTTP.

This chapter is long, so it is cut into sections. Each page takes one
part of a model, lists every option, and shows the SQL each one produces.

| Page | What it covers | In Django |
| --- | --- | --- |
| [A first model](first-model.md) | one model line by line, its table, what the derive gives, from the struct to the table | `class Train(models.Model)` |
| [Fields and column types](fields.md) | which Rust type gives which SQL type, `NULL`, every type zeste knows | the field classes: `CharField`, `IntegerField`, `JSONField`… |
| [Column options](column-options.md) | lengths, defaults, unique columns, indexed columns, generated columns | `max_length`, `default`, `db_default`, `unique`, `db_index` |
| [Types of your own](custom-types.md) | storing an `enum` or any type of yours in a column | custom fields, `choices` |
| [Primary keys](primary-keys.md) | `id` and its type (`StationId`, a key of one table only), another key, UUIDs, keys the application gives, keys sent with a prefix | `primary_key=True`, `AutoField` |
| [Foreign keys](foreign-keys.md) | pointing to another model, what a deletion does, a key to a model the crate cannot name | `ForeignKey`, `on_delete`, `ForeignKey("app.Model")` |
| [Reverse and many-to-many relations](relations.md) | walking a key backwards, link tables | `related_name`, `ManyToManyField` |
| [Trees](trees.md) | rows that have a parent among themselves | `django-mptt`, `django-treebeard` |
| [Indexes and constraints](constraints.md) | indexes on several columns, unique together, checks | `Meta.indexes`, `Meta.constraints` |
| [Scopes and scoped models](scopes.md) | named queries on a model; models with no default query | managers, `objects.published()` |
| [Sharing fields](field-groups.md) | fields written once, used by several models | abstract models, mixins |
| [Writing objects](writing.md) | `insert`, `save`, `update`, `delete` on an object | `obj.save()`, `obj.delete()` |
| [Behaviours and hooks](behaviours-and-hooks.md) | what every write of a model does | `auto_now`, `save()` overrides, signals |
| [Reference](reference.md) | every attribute and every key, in tables | |

**Start with [A first model](first-model.md)**: it holds the ideas the
other pages take for granted.
