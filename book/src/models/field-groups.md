# Sharing fields

Several models often have the same fields: `created` and `updated` on
every table, an image with its width and height, the columns a user
model needs to sign in. In Django you write them once in an abstract
model or a mixin, and inherit from it:

```python
class Tracked(models.Model):
    created = models.DateTimeField(auto_now_add=True)
    updated = models.DateTimeField(auto_now=True)

    class Meta:
        abstract = True

class Shelf(Tracked):
    name = models.CharField(max_length=100)
```

Rust structs have no inheritance. zeste has *field groups* instead: fields
written once, and pasted into each struct that asks for them, before the
derives read the struct.

## Defining a group

```rust
zeste::field_group! {
    tracked {
        #[column(db_default = "now()")]
        pub created: Timestamp,
        #[column(db_default = "now()")]
        pub updated: Timestamp,
    }
}
```

[`field_group!`](api:zeste::field_group!) takes a name, `tracked`, and a list of fields written
exactly as in a struct, with their attributes and doc comments. The group
can have a doc comment too, above its name.

## Using it

```rust
#[zeste::with_fields(tracked)]
#[derive(Debug, Clone, Model)]
#[model(table = "shelf")]
pub struct Shelf {
    pub id: ShelfId,
    #[column(max_length = 100)]
    pub name: String,
}
```

`#[zeste::with_fields(tracked)]` adds the group's fields at the end of the
struct. For the derive, and for the rest of your code, `Shelf` simply has
four fields: `id`, `name`, `created` and `updated`. It has the columns,
the paths (`Shelf::created()`), and the migrations create them.

**Write `with_fields` above the derives.** Attributes run from top to
bottom: the fields must be in the struct before [`#[derive(Model)]`](api:derive@zeste::Model) reads
it. Below the derive, the fields would arrive too late, and the derive
would not see them.

Several groups can be included at once: `#[zeste::with_fields(tracked,
flags)]`.

## Groups across crates

A group is visible in its own crate. Written `pub`, it can be used from
other crates, by its path:

```rust
// in a crate `common-models`
zeste::field_group! {
    pub tracked { … }
}

// in another crate
#[zeste::with_fields(common_models::tracked)]
#[derive(Debug, Clone, Model)]
pub struct Shelf { … }
```

(A group is a macro behind the scenes, so it can also be imported with
`use common_models::tracked;` and named alone.)

## Groups that zeste gives

| Group | Fields | For |
| --- | --- | --- |
| `zeste::behaviours::tracking` | `created`, `updated` (`timestamp with time zone`, default `now()`) | the [`Tracking`](../behaviours.md) behaviour |
| `zeste::behaviours::flags` | `flags` (`character varying(30)[]`, default `'{}'`) | the [`Flags`](api:zeste::behaviours::Flags) behaviour |
| `zeste::behaviours::content` | `content_src`, `content_html` (`text`, default `''`) | the [`Content`](api:zeste::behaviours::Content) behaviour (markdown) |
| `zeste::images::image` | `image` (a `File`), `image_width`, `image_height` | [Images](../images.md) |
| `zeste_auth::user_base` | `password`, `last_login`, `is_active` | [Signing in](../signing-in.md): Django's `AbstractBaseUser` |
| `zeste_auth::user_confirmed` | `is_confirmed` (default `true`) | [Signing in](../signing-in.md#confirmed): an address to confirm at sign-up |

The sample's user model, for example:

```rust
// sample/crates/accounts/accounts-models/src/user.rs
#[zeste::with_fields(zeste_auth::user_base, zeste_auth::user_confirmed)]
#[derive(Debug, Clone, Model)]
#[model(table = "accounts_user")]
pub struct User {
    pub id: UserId,
    pub username: String,
    // … and `password`, `last_login`, `is_active`, `is_confirmed` from the groups
}
```

A behaviour checks, when the application compiles, that the model has the
columns it needs. Including its group is the easy way to have them.

## Not only for models

A field group is a list of fields, and any struct can include it. The
same mechanism works for [filtersets](../filters.md),
[serializers](../serializers.md) and [inputs](../inputs.md): the filters
every list of located objects has, the output fields that go with
`tracked`.

A group can leave a name open, given by each struct that includes it.
This is how a group of filters can name the paths of a model it does not
know:

```rust
zeste::field_group! {
    location_filters {
        #[filter(path = Root::location().city())]
        pub city: Option<String>,
    }
}

#[zeste::with_fields(location_filters(Root = Storage))]
#[derive(Debug, Default, FilterSet)]
#[filterset(model = Storage)]
pub struct StorageFilters {
    #[filter(path = Storage::status())]
    pub status: Option<String>,
}
```

`Root = Storage` replaces `Root` by `Storage` in the group's fields.

## What a group cannot do

- It adds **fields only**: not attributes of the struct
  (`#[model(..)]`, `#[index(..)]`, `#[reverse(..)]`). Write those on each
  model.
- It cannot add methods. Write a trait, or functions, for shared code.
- Two groups, or a group and the struct, cannot define the same field.

> **Coming from Django:** there is no table for the group and no
> inheritance between models: `Shelf` is not a `Tracked`. Django's
> multi-table inheritance (a child table with a one-to-one key to its
> parent) has no equivalent; write the two models and the
> [one-to-one key](foreign-keys.md#one-to-one-relations) yourself.

Next: [Writing objects](writing.md).
