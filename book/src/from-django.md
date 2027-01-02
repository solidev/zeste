# zeste for Django developers

This page is a map. On the left, a Django or Django REST framework name
you know; on the right, where the same idea lives in zeste, and the
chapter that explains it. Read it when you think "how do I write
`get_queryset` here?".

zeste keeps most of Django's ideas, but moves many decisions from run time
to compile time, and makes explicit what Django does implicitly. The last
section lists the main differences of spirit.

## The project

| Django | zeste | Chapter |
| --- | --- | --- |
| `django-admin startproject` | `zeste new` | [Starting a project](starting.md) |
| `manage.py startapp` | `zeste add domain` | [Starting a project](starting.md) |
| an app | a *domain*: one crate per layer (`<domain>-models`, `<domain>-api`…) | [Organising an application](crates.md) |
| `INSTALLED_APPS`, `ROOT_URLCONF` | `app()`: `.models(..)`, `.api(..)`, `.with(..)` | [The command line](cli.md#the-application-described-once) |
| `settings.py` | environment variables (`DATABASE_URL`, `BIND`, …) and Rust code in `app()` | [The command line](cli.md) |
| `manage.py` | `zeste` (the tool), and the application's binary | [The command line](cli.md) |
| a management command | `Cli::command("name", "about", function)` | [The command line](cli.md) |
| `manage.py createsuperuser` (`--noinput`, `DJANGO_SUPERUSER_PASSWORD`) | `createsuperuser` (`--noinput`, `ZESTE_SUPERUSER_PASSWORD`), added by `zeste-auth` | [Signing in](signing-in.md#creating-users-and-setting-passwords) |
| `PASSWORD_HASHERS` | `Auth::iterations(n)` (PBKDF2, the default), `.argon2()`, `.hasher(..)` writes; pbkdf2 and argon2 always read, `.also_read(..)` for more | [Signing in](signing-in.md#passwords) |
| `manage.py changepassword <user>` | `changepassword <user>`, added by `zeste-auth` | [Signing in](signing-in.md#creating-users-and-setting-passwords) |
| `runserver` | `zeste serve` | [The command line](cli.md#serving) |
| `inspectdb` | `zeste inspect` | [Starting from a database](inspect.md) |
| middleware | a plugin's hook ([`Around`](api:zeste::api::Around)) | [Plugins](plugins.md) |
| a reusable app (`django-cors-headers`, …) | a plugin, `.with(..)`, behind a Cargo feature | [Plugins](plugins.md) |

## Models

| Django | zeste | Chapter |
| --- | --- | --- |
| `class Book(models.Model)` | `#[derive(Model)] struct Book` | [Models](models/index.md) |
| `Meta.db_table` | `#[model(table = "…")]` (always given) | [Models](models/index.md) |
| `CharField(max_length=200)` | `String` with `#[column(max_length = 200)]` | [Models](models/index.md) |
| `null=True` | `Option<T>` | [Models](models/index.md) |
| `models.TextChoices`, `choices=` | `#[derive(TextChoices)]` on an enum, the column of that type (`max_length`) | [Types of your own](models/custom-types.md) |
| a PostgreSQL `ENUM` type (no Django field: `django-enumfields`, raw SQL) | `#[derive(EnumType)]`: the migrations create the type, `ADD VALUE` and `RENAME VALUE` for its changes | [Types of your own](models/custom-types.md#enum-types) |
| django-pghistory's context (the user for its triggers) | `Application::locals_user_id()`, `.locals(..)`: `set_config('app.user_id', …, true)` with every transaction of the request | [Transactions](queries/transactions.md#who-writes) |
| `JSONField` | `Json<T>`, `T` a type of yours with `#[zeste::json]` (the keys typed, the body checked, `zeste dbcheck` reading the rows); `Json` for any JSON | [Fields](models/fields.md#json) |
| django-tinymce, a rich text with tables in HTML | `Json<Table<Lang>>` beside the text (feature `table`): a grid checked as it is read, rendered by `html(lang)` | [Tables in a text](models/tables.md) |
| `stats__billitems_6m__gt=0`, `stats__storages__contains=[12]`, `gammes__has_key="1G"` | `Provider::stats().billitems_6m().gt(0)`, `.storages().contains([s])`, `.gammes().has_key(Gamme::Fresh)` | [Lookups](queries/lookups.md#json) |
| `django-guardian`, tables of grants of one's own, a manager's `readable(user)`, a serializer's `user_level` | `#[derive(Levels)]`, `#[model(grants(target = M, levels = L))]`, `M::granted(user, level)` in a mode's query, `#[computed(levels = M)]` | [Per object](permissions-objects.md) |
| `BinaryField` | [`Bytes`](api:zeste::db::types::Bytes): `bytea`, base64 in JSON, left out of inputs from the model unless named | [Fields](models/fields.md#bytes) |
| `DateField`, `DateTimeField`, `TimeField`, `DurationField` | `Date`, `Timestamp`, `Time`, [`Interval`](api:zeste::db::types::Interval) | [Fields](models/fields.md#dates-and-times) |
| `datetime`, `date`, `time`, `timedelta`, `zoneinfo` | jiff's `Timestamp` (aware) or `civil::DateTime` (naive), `civil::Date`, `civil::Time`, `SignedDuration`, `tz::TimeZone`: `zeste::db::jiff` | [Dates and times](queries/dates.md) |
| `default=…` | `#[column(default = value)]`, a Rust value the inputs write, or a default in the input | [Column options](models/column-options.md#default-a-value-for-the-inputs), [Inputs](inputs.md) |
| `db_default=…` | `#[column(db_default = "SQL")]` | [Column options](models/column-options.md#db_default-the-databases-default) |
| `ForeignKey(Author, on_delete=…)` | `author_id: AuthorId` with `#[fk(Author, on_delete = …)]` | [Models](models/foreign-keys.md) |
| `BigAutoField` (`id`) | `pub id: BookId`, the alias the derive makes: a key of that table only | [Primary keys](models/primary-keys.md#typed-keys) |
| `ForeignKey("app.Model", …)`, a lazy reference | `#[fk(table = "app_model")]`, typed `zeste::table_key!("app_model")`; its relation declared apart, [`zeste::relations!`] | [Organising an application](crates.md#a-key-that-points-the-other-way) |
| `related_name` / `book_set` | `reverse = books` on the key, or `#[reverse(..)]` on the target: never implicit | [Models](models/index.md) |
| `ManyToManyField` | `#[m2m(name = …, through = "…", from = "…", to = "…")]` | [Models](models/index.md) |
| `Meta.indexes`, `unique_together`, `constraints` | `#[index(..)]`, `#[unique(..)]`, `#[check(..)]` | [Models](models/index.md) |
| an abstract model, a mixin | a *field group* (`#[with_fields(..)]`) or a *behaviour* | [Behaviours](behaviours.md) |
| a custom manager, `objects.published()` | a *scope*: `impl Book { fn published() -> Query<Book> }` | [Models](models/index.md), [Queries](queries/index.md) |
| a default manager that filters | `#[model(scoped)]`: no default query at all | [Models](models/index.md) |
| signals (`post_save`, …) | none: a hook of the resource, a behaviour, or a function called by name | [Inputs](inputs.md#hooks), [Behaviours](behaviours.md) |

## Queries

| Django | zeste | Chapter |
| --- | --- | --- |
| `Book.objects.filter(year__gt=1970)` | `Query::<Book>::new().filter(Book::year().gt(1970))` | [Queries](queries/index.md) |
| `"author__name"` | `Book::author().name()`: a typed path | [Queries](queries/index.md) |
| `Q(a) \| Q(b)`, `~Q(a)` | `a \| b`, `!a` on conditions | [Queries](queries/index.md) |
| `F("price")` | the path itself, `Book::price()` | [Queries](queries/index.md) |
| `Coalesce`, `Greatest`, `Least`, `NullIf`, `Concat`, `Cast`, `Lower`, `Length`, `Round`… | `func::coalesce((a, b))`, `func::greatest((..))`, `func::least((..))`, `func::null_if(a, b)`, `func::concat((..))`, `.cast::<U>()`, `.lower()`, `.length()`, `.round()`… | [Expressions](queries/expressions.md) |
| `name__contains`, `__startswith`, `__endswith`, `__iendswith` (and the other `i…` lookups) | `.contains(t)`, `.startswith(t)`, `.endswith(t)`, `.iendswith(t)`, `.icontains(t)`… on a text path | [Lookups](queries/lookups.md) |
| `TrigramSimilarity("name", t)`, `TrigramWordSimilarity` | `Book::name().similarity(t)`, `.word_similarity(t)`, zeste's feature `trigram` | [Lookups](queries/lookups.md#similar-texts-trigram-similarity) |
| `filter(name__trigram_similar=t)` | `Book::name().similar_to(t, 0.3)`: the threshold is the query's | [Lookups](queries/lookups.md#similar-index) |
| `SearchVectorField`, `SearchQuery(t, search_type="websearch", config="french")`, `SearchRank`, `SearchHeadline`, `GinIndex` | `TsVector`, `TsQuery::websearch(t).config("french")`, `.matches(q)`, `.rank_cd(q)`, `.headline(q)`, `#[index(gin(col))]`; `#[search(.., stored("french"))]` | [Lookups](queries/lookups.md#full-text) |
| pgvector-python: `VectorField`, `HalfVectorField`, `CosineDistance("embedding", q)`, `L2Distance`, `MaxInnerProduct`, `HnswIndex`, `IvfflatIndex` | `Vector`, `HalfVec`, `Chunk::embedding().cosine_distance(&q)`, `.l2_distance`, `.max_inner_product`, `#[index(hnsw(embedding, cosine))]`, `ivfflat(..)`, zeste's feature `vector` | [Vector search](vectors.md) |
| embeddings computed outside Django (a script, a Celery task) | `#[embed(..)]` on the model, `zeste::embed::Embeddings`, the command `embed`, the job `zeste.embed`, `semantic(..)` on a resource | [Vector search](vectors.md#embeddings) |
| `StringAgg("name", ",")`, `ArrayAgg("name")` | `func::string_agg(Book::name(), ",")`, `Book::name().array_agg()`, both sorted by the value | [Aggregates](queries/aggregates.md#joining-the-texts-of-a-group-string_agg) |
| `Case(When(…, then=…), default=…)` | `func::case().when(cond, value).default(value)` | [Expressions](queries/expressions.md#conditional-values-case) |
| `Count("id", filter=Q(…))` | `func::count().filter(cond)`, or on a relation `Book::reviews().filter(\|r\| …).count()` | [Aggregates](queries/aggregates.md) |
| `date__year=2026`, `ExtractMonth`, `TruncMonth`, `tzinfo=` | `.year().eq(2026)`, `.month()`, `.trunc(Unit::Month)`, `.in_zone(jiff::tz::get!("Europe/Paris"))` (with `use zeste::query::jiff;`) | [Dates and times](queries/dates.md) |
| `.values_list("title", "author__name")` | `.select((Book::title(), Book::author().name()))`, read with `db.rows`: typed tuples | [Choosing the columns](queries/selecting.md) |
| `.values(…)` | a struct that derives [`Row`](api:zeste::Row), `.select(BookSheet::columns())` | [Rows of your own](queries/rows.md) |
| `.union()`, `django-cte` | `union`, `Cte::of`, `Cte::recursive_of` | [CTEs and unions](queries/ctes-and-unions.md) |
| `.annotate(n=Count("books"))` | `Author::books().count()` in a serializer's `#[annotated]`, or in a query; the objects and the value: `db.rows(&authors.also(Author::books().count()))` | [Queries](queries/aggregates.md), [Serializers](serializers.md) |
| `select_related`, `prefetch_related` | not needed: nested fields are loaded per page, in one query each | [Serializers](serializers.md) |
| `.distinct()` after a filter through a many relation | not needed: such a filter is an `EXISTS` | [Queries](queries/index.md) |
| `select_for_update()` | a lock on the query | [Queries](queries/index.md) |
| `Model.objects.raw()`, `cursor.execute()`, checked as sqlx's `query_as!` | `zeste::db::Statement<Params, Row>`, `db.fetch`, prepared by `zeste dbcheck` | [Raw SQL](queries/raw-sql.md#checked) |
| `.iterator()` on a server-side cursor, sent on as it is read | `let mut rows = db.stream(&q).batches(1000); while let Some(batch) = rows.next().await? { … }`: in the query's order, one snapshot | [Running a query](queries/running.md#stream) |
| `.iterator(chunk_size=2000)` | `let mut chunks = db.chunks(&q, 2000); while let Some(rows) = chunks.next().await? { … }`: by the key, one query a chunk, nothing held between two | [Running a query](queries/running.md#large-reads-chunks) |
| `first()`, `last()`, `latest("d")`, `earliest("d")` | `db.first(&q)`, `db.last(&q)` (by the key when the query has no order), `db.latest(&q, \|b\| b.d())`, `db.earliest(…)`: an `Option` | [Running a query](queries/running.md) |
| `get_or_create`, `update_or_create` | `db.get_or_create(&book, BookUnique::Isbn)`, `db.update_or_create(&book, by, &[BookColumn::Title])`: one `INSERT … ON CONFLICT` | [Writing rows](queries/writing.md#creating-or-updating-one-object) |
| `bulk_create`, `bulk_update` | `db.bulk_create(&books)`, `db.bulk_create_with(&books, Conflicts::…)`, `db.bulk_update(&books, &columns)` | [Writing rows](queries/writing.md#writing-many-rows) |
| `bulk_create` of objects with their `pk`, `auto_now_add` worked around (an import) | `db.bulk_restore(&books)`: keys and dates as the objects hold them | [Writing rows](queries/writing.md#rows-as-they-are) |
| `transaction.atomic()` | `db.begin()`; every write of a resource is already a transaction | [Queries](queries/index.md), [Inputs](inputs.md) |
| `makemigrations` / `migrate` / `showmigrations` | `zeste make` / `zeste migrate` / `zeste status` | [Migrations](migrations.md) |
| `makemigrations --check` | `zeste check` (and the test `zeste new` writes) | [Migrations](migrations.md) |
| `DATABASES`, routers, `.using()` | [`Db`](api:zeste::db::Db), replicas, `ctx.database(name)` | [Databases](databases.md) |

## The API

| DRF | zeste | Chapter |
| --- | --- | --- |
| `ModelViewSet` | [`#[derive(Resource)]`](api:derive@zeste::Resource) | [Resources](resources.md) |
| `lookup_field = "slug"` | `#[resource(lookup = slug)]`: a unique text field | [Resources](resources.md#lookup) |
| a router, `urls.py` | `Api::new("domain").resource::<R>()` | [Resources](resources.md) |
| `DefaultRouter(trailing_slash=False)` | the default: `/trains`, `/trains/{id}` | [Resources](resources.md#trailing-slashes) |
| `DefaultRouter()` (`trailing_slash=True`), `/trains/` | `Application::trailing_slash(TrailingSlash::Always)`, or one domain's `Api::trailing_slash(..)` | [Resources](resources.md#trailing-slashes) |
| `APPEND_SLASH`, its `301` | none: the other form is a 404 | [Resources](resources.md#trailing-slashes) |
| `drf-nested-routers`' `NestedSimpleRouter(router, "trains", lookup="train")`, `/trains/{train_pk}/wagons/` | `nested(under = TrainResource, by = train_id)` on the child, with zeste's feature `nested-routes`: `/trains/{train}/wagons` | [Nested routes](nested-routes.md) |
| a nested viewset's `get_queryset` filtering on `self.kwargs["train_pk"]`, its `perform_create` setting the train | done by zeste: the list and the objects filtered by the parent, its key set from the URL, the parent read through its own resource (unseen: 404) | [Nested routes](nested-routes.md#what-is-checked) |
| deeper nesting (`/regions/{region_pk}/stations/{station_pk}/notes/`) | a named form: `nested(name = "in_region", ..)` on stations, `under = StationResource::in_region` on notes | [Nested routes](nested-routes.md#chains) |
| `ModelSerializer` (reading) | [`#[zeste::serializer(model = M, ..)]`](api:zeste::serializer), the *output*; [`#[derive(Serializer)]`](api:derive@zeste::Serializer) written by hand | [Serializers](serializers.md) |
| `ModelSerializer` (writing), `validate_<field>`, `validate` | [`#[zeste::input(model = M, ..)]`](api:zeste::input), the *input*; [`#[derive(Input)]`](api:derive@zeste::Input) | [Inputs](inputs.md) |
| `Meta.fields = "__all__"`, `fields = [..]`, `exclude = [..]` | `fields = all`, `fields(a, b)`, `exclude(a, b)` | [Serializers](serializers.md#fields-from-the-model) |
| `extra_kwargs`, a declared field over a column | a field of the column's name, its keys added, its type `_` | [Serializers](serializers.md#fields-written-beside-them), [Inputs](inputs.md#what-the-model-gives) |
| `read_only_fields` | a column the input leaves out: `exclude(..)`, or `fields(..)` | [Inputs](inputs.md#what-the-model-gives) |
| `UniqueValidator`, `UniqueTogetherValidator` from the model | the model's `#[column(unique)]`, `#[unique(on(..))]`, read by `#[zeste::input]` | [Inputs](inputs.md#what-the-model-gives) |
| a model field's `default=`, `db_default=` | `#[column(default = expr)]` (Rust, for the inputs), `#[column(db_default = "SQL")]` | [Column options](models/column-options.md#default-a-value-for-the-inputs) |
| `read_only=True` / `write_only=True` | a field only in the output / only in the input | [Serializers](serializers.md) |
| `source="author_id"` | `#[field(name = "author")] author_id` | [Serializers](serializers.md) |
| a nested serializer | `#[nested(key = …)]`, `#[nested(many, by = …)]` | [Serializers](serializers.md) |
| `SerializerMethodField` | `#[computed(loader = …)]`, called once per page | [Serializers](serializers.md) |
| dynamic fields (`?fields=`) | built in: `fields`, `omit`, `include` | [Serializers](serializers.md) |
| `perform_create`, `perform_update`, `save()` | a hook: `impl Writes for R` | [Inputs](inputs.md#hooks) |
| `django-filter`'s `FilterSet` | `#[derive(FilterSet)]` | [Filters](filters.md) |
| `search_fields` | `#[search(path, mode)]` | [Filters](filters.md) |
| `ordering_fields`, `Meta.ordering` | `#[ordering(by(..), default(..))]` | [Filters](filters.md) |
| `PageNumberPagination` | built in, the default; `{parameters, nav, results}` | [Pagination](pagination.md) |
| `LimitOffsetPagination` | `#[resource(pagination = limit_offset)]` | [Pagination](pagination.md#limit-offset) |
| `CursorPagination` | `#[resource(pagination = cursor)]`: keyset, any of the resource's orderings | [Pagination](pagination.md#cursor) |
| `pagination_class = None` | `#[resource(pagination = none, max_rows = N)]`: a bare array, a 400 beyond `N` rows | [Pagination](pagination.md#none) |
| `DEFAULT_PAGINATION_CLASS` | `Application::pagination(..)` | [Pagination](pagination.md#choosing) |
| a paginator's `count` (a `COUNT(*)` each page) | `count = exact`, `estimate` or `none` | [Pagination](pagination.md#count) |
| a large table's list, slow with a filter that keeps few rows | `#[resource(walk = "300ms")]`; on a query, `.found_first()` | [Pagination](pagination.md#walk) |
| `SET LOCAL statement_timeout` in an `atomic()` block | `db.within(Duration::from_millis(300))`, and `Error::is_timeout()` | [Limits](limits.md#a-limit-for-some-statements) |
| `@action(detail=True)` | `#[action(POST)]` taking the object | [Actions](actions.md) |
| `@action(detail=False)` | `#[action(GET)]` without the object | [Actions](actions.md) |
| a viewset made of mixins, each with its `@action`s | named action sets: `#[actions(set = Scans)] impl R` in a file each, `#[resource(.., actions(Scans, Options))]` | [Actions](actions.md#action-sets) |
| `APIView`, its `get` and `post` methods | [`#[derive(View)]`](api:derive@zeste::View), its actions with `path = ""` | [Views](views.md) |
| `@api_view(["POST"])` | [`#[endpoint(POST, path = "…", rule(..))]`](api:zeste::endpoint) | [Views](views.md#an-endpoint-a-view-of-one-action) |
| `path("lines/<int:line>/", …)`, the view's keyword arguments | `path = "lines/{line}"`, `#[path] line: LineId` | [Views](views.md#segments), [Actions](actions.md#segments) |
| `Response(data)` in an action, `@extend_schema(responses=…)` | a typed answer: an output, a `Row`, a struct that derives [`JsonSchema`](api:derive@zeste::JsonSchema) | [Actions](actions.md#what-it-answers) |
| query parameters read by hand | typed parameters, [`#[derive(Parameters)]`](api:derive@zeste::Parameters) | [Parameters](parameters.md) |
| authentication classes | an [`Authenticate`](api:zeste::api::Authenticate) implementation, or `zeste-auth` | [Authentication](authentication.md) |
| `djangorestframework-simplejwt` | `zeste-auth`: `POST /auth/token`, `/auth/token/refresh` (`.prefix("")`: `/token`) | [Signing in](signing-in.md) |
| simplejwt's `ROTATE_REFRESH_TOKENS`, `BLACKLIST_AFTER_ROTATION` | `.rotate_refresh()`: the old refresh token refused | [Signing in](signing-in.md#rotation) |
| simplejwt's `token_blacklist` app, `TokenBlacklistView`, `flushexpiredtokens` | zeste-auth's own table `zeste_auth_blacklist`, `POST /auth/logout`, `auth-clean` | [Signing in](signing-in.md#signing-out) |
| DRF's `TokenAuthentication` (`authtoken`), django-rest-knox, GitHub's personal access tokens | `.api_tokens()`: named, hashed, revocable tokens, `Bearer zeste_…` or `Token zeste_…` | [Signing in](signing-in.md#api-tokens) |
| dj-rest-auth's `/auth/user/` (`GET`, `PATCH`) | `GET`/`PATCH /auth/me`, `.me::<Out, In>()` | [Signing in](signing-in.md#who-am-i) |
| dj-rest-auth's `/auth/password/change/` | `POST /auth/password` (`old_password`, `new_password`) | [Signing in](signing-in.md#changing-ones-password) |
| dj-rest-auth's `/auth/logout/` | `POST /auth/logout`; everywhere, `/auth/logout/all` | [Signing in](signing-in.md#signing-out) |
| `user.set_password(p); user.save()` (the user's sessions end) | `zeste_auth::passwords::<User>(&app)?.set(&db, id, p)` (the user's refresh tokens refused); `Passwords::sign_out(&db, id)` without a new password | [Signing in](signing-in.md#signing-out) |
| dj-rest-auth's `/registration/` with allauth (`ACCOUNT_EMAIL_VERIFICATION = "mandatory"`), djoser's `POST /users/` and `/users/activation/` | `.registration::<In>()`: `POST /auth/register` by the application's input, the address to confirm (`AuthUser::CONFIRMED`, allauth's `EmailAddress.verified`) by `/auth/activate/process` | [Signing in](signing-in.md#signing-up) |
| allauth's email confirmation of a changed address (`EmailAddress`, `/registration/verify-email/`) | `.verify_email()`: the new address waits in `zeste_auth_email`, `POST /auth/email/confirm` | [Signing in](signing-in.md#email-verification) |
| djoser's `EMAIL` templates and `ACTIVATION_URL`, `PASSWORD_RESET_CONFIRM_URL`; allauth's `account/email/*` templates | the mailer's templates `auth_register`, `auth_email_confirm`… of the same name; `.links(Links::base(..))` | [Signing in](signing-in.md#mails) |
| `request.user` | `ctx.user`, an [`Identity`](api:zeste::api::Identity) | [Authentication](authentication.md) |
| `permission_classes` | `#[rule(..)]` | [Permissions](permissions.md#rules) |
| `get_queryset` filtering on the user | a *mode*: `#[mode(.., query = …)]` | [Permissions](permissions.md#modes) |
| `has_object_permission` | the mode's query: an object outside it is a 404 | [Permissions](permissions.md#modes) |
| `AnonRateThrottle` | `Throttle::anonymous("100/hour")` on the application, `throttle(anonymous = "…")` on a resource, view, endpoint or action | [Throttling](throttling.md) |
| `UserRateThrottle` | `.user("1000/hour")`, `throttle(user = "…")` | [Throttling](throttling.md) |
| `ScopedRateThrottle`, `throttle_scope` | `throttle(scope = "name")`, its rate there or in `.scope(name, rate)` | [Throttling](throttling.md#scopes) |
| `DEFAULT_THROTTLE_CLASSES`, `DEFAULT_THROTTLE_RATES` | `Application::throttle(Throttle::anonymous(..).user(..))`; `ZESTE_THROTTLE_ANON`, `ZESTE_THROTTLE_USER` | [Throttling](throttling.md) |
| `throttle_classes = []` on a view | `throttle(none)` | [Throttling](throttling.md#none) |
| `NUM_PROXIES` | `Application::trusted_proxies(vec![..])`: the proxies by address | [Throttling](throttling.md#trusted-proxies) |
| `drf-spectacular` | built in: `zeste openapi` | [OpenAPI](openapi.md) |
| `SpectacularSwaggerView`, `SpectacularRedocView`, `SpectacularAPIView` | the docs plugin: `/docs` (Scalar), `/openapi.json` | [API documentation](docs.md) |
| `SERVE_PUBLIC = False`, the schema generated for `request.user` | the default: each user is served what the rules let them call | [OpenAPI](openapi.md#the-document-each-user-is-served) |
| renderers (CSV, xlsx) | `?format=csv`, `?format=xlsx` | [Exports](exports.md) |
| `APIClient`, `APIRequestFactory` | [`Client`](api:zeste::testing::Client): `t.client()`, each answer held to the OpenAPI document | [Testing](testing.md#the-client) |
| `APIClient.force_authenticate(user)` | `client.as_user(&user)`, `client.as_identity(Identity { .. })` | [Testing](testing.md#the-client) |
| `APIClient.login`, `credentials(HTTP_AUTHORIZATION=…)` | `client.sign_in(username, password)`, `client.token(t)` | [Testing](testing.md#the-client) |
| `APITestCase`, `TestCase` | `#[zeste::test]`: a transaction rolled back | [Testing](testing.md#two-ways-to-isolate-a-test) |
| `TransactionTestCase` | `#[zeste::test(schema)]`: a schema of the test's own | [Testing](testing.md#two-ways-to-isolate-a-test) |
| fixtures, `loaddata`, `setUpTestData` | `seed = "file.sql"` (once), `sql = "file.sql"` (each test) | [Testing](testing.md#data-the-seed-and-the-fixtures) |
| `assertNumQueries` | `t.queries(..).await.assert_count(n)` | [Testing](testing.md#what-a-test-reads-besides-the-answer) |
| `mail.outbox` | `t.mail()` | [Testing](testing.md#what-a-test-reads-besides-the-answer) |
| Celery's `ALWAYS_EAGER` | `t.jobs().run_all().await` | [Testing](testing.md#what-a-test-reads-besides-the-answer) |
| `override_settings` | `#[zeste::test(app = …)]`: the application the test builds | [Testing](testing.md#settings-and-other-applications) |

## Around the API

| Django | zeste | Chapter |
| --- | --- | --- |
| `django.core.mail`, anymail | the mail plugin | [Mail](mail.md) |
| Celery, django-q | the jobs plugin | [Jobs](jobs.md) |
| Celery's `revoke(task_id, terminate=True)`, `soft_time_limit` | `jobs.cancel(db, run)`, `jobs-cancel`, `ctx.cancelled()`; `Job::timeout` | [Cancelling a run](jobs.md#cancel) |
| `subprocess.Popen` in a task, `start_new_session=True` | `ctx.command(command)`: its process group stopped with the run | [A child process](jobs.md#child-process) |
| `celery-once`, a task's lock against duplicates | `Job::dedupe` | [Twice the same work](jobs.md#dedupe) |
| a queue with one worker, a Redis semaphore, `worker_concurrency` per queue | `Job::limit`, `Limit::new(key, n)` | [At most N at a time](jobs.md#limits) |
| `FileField`, django-storages | `File` columns and the storage plugin | [Files](files.md) |
| django-modeltranslation (`TranslationOptions`, `title_en`) | `#[i18n]` fields, a column per language | [Translated fields](models/translated-fields.md) |
| `LANGUAGE_CODE`, DRF's own French ("Ce champ est obligatoire.") | zeste's messages in the request's language, French shipped | [zeste's own messages](messages.md) |
| `LOCALE_PATHS` (a project translating Django) | `app.translations(libraries!())`, `locale/<library>/<code>.po` | [Translating a library](translations.md#libraries-translated) |
| `gettext`, `ngettext`, `pgettext`, `{% translate %}`, `makemessages`, `locale/*.po` | `tr!`, `#[derive(Translate)]`, `zeste messages`, `locale/<code>.po` per crate, read when it compiles | [Translations](translations.md) |
| `LocaleMiddleware`, `Accept-Language`, `Content-Language` | `Application::languages::<Lang>()`, `?lang=`, `user_language` | [Translated fields](models/translated-fields.md#api) |
| `TemplateView`, `render()`, `i18n_patterns`, `{% url %}`, `handler404` | pages, a path per language, askama | [Pages](pages/index.md) |
| an app's `templates/<app>/books_list.html`, `template_name` | the template beside the view's Rust, `#[zeste::template("list.html")]`; the project's `templates/` for what pages share | [Where templates live](pages/templates.md#where) |
| `ListView`, `DetailView` as classes | `#[derive(PageSet)]`: `list(..)`, `detail(..)`, `#[rule]`, `#[search]`, `#[ordering]` | [Page sets](pages/page-sets.md) |
| `ListView`, `DetailView`, `FilterView`, context processors | `page.listing(query).filters::<F>().search(..).order(..)`, `page.object(..)`, `Common` | [Lists and details](pages/lists.md) |
| `ModelForm`, `CreateView`, `UpdateView`, `DeleteView` | the model's input: `page.create::<I>()`, `page.update::<I>(&row)`, `page.delete(&row)`, a `FormState` | [Forms and writes](pages/forms.md) |
| `login_required`, `LOGIN_URL`, `staff_member_required`, django-ratelimit on a view | `Page::allow(Who::…)`, `Pages::sign_in(..)`, `Page::throttle(..)` | [Users and rights](pages/users.md) |
| `urls.py` of a site, `include()`, `app_name`, `APPEND_SLASH` | the most specific page, `Pages::include`, names `blog:…`, one form of each path (a `301`) | [Routing](pages/routing.md) |
| `handler403`, `handler500`, `400.html` | `Pages::status_page`, `Pages::error`; JSON for a client that asks JSON | [Pages](pages/errors.md) |
| `staticfiles`, WhiteNoise | `Assets::folder`, `Assets::embedded` (in the binary) | [Pages](pages/assets.md#assets) |
| `django.contrib.sitemaps`, syndication (RSS) | `Sitemap`, `SitemapIndex`, `Feed` | [Pages](pages/assets.md#xml) |
| `django.contrib.redirects` | `zeste::pages::Redirects` | [Pages](pages/assets.md#redirects) |
| `cache_page`, `vary_on_cookie`, `ConditionalGetMiddleware` | `Page::cached(ttl).reads(..)`, `.by(By::User)` | [Pages](pages/cache.md) |
| `{% cache %}` in a template, `make_template_fragment_key` | `PageCall::fragment(..)`, a `Fragment`: its tables found by themselves, nested pieces, `.tag(..)` and `Cache::touch` | [Pages](pages/cache.md#fragments) |
| `SessionMiddleware`, `CsrfViewMiddleware` | zeste-auth's `Cookies`, the origin checked | [Signing in](signing-in.md#cookies) |
| `FileResponse` from a view (`as_attachment`, `filename`), `Range` and conditional `GET` (`ConditionalGetMiddleware`) for files | an action that answers `Result<Download, ApiError>` (`Download::stored`, `streamed`, `bytes`): files streamed, `Range`, `ETag`, 304 | [Actions](actions.md#a-file), [Files](files.md#ranges) |
| `@cache_control(private=True, max_age=3600)` on a file's view | `Download::cache(Cache::private(Duration::from_secs(3600)))`; `Application::download_cache(..)` for every file | [Files](files.md) |
| `request.upload_handlers`, `TemporaryFileUploadHandler`, `FILE_UPLOAD_MAX_MEMORY_SIZE` | an action argument `Uploads`: the form read as it comes, after the rules; `part.save_to(path)`, `part.save(storage, key)` | [Files](files.md#uploads-streamed) |
| `DATA_UPLOAD_MAX_MEMORY_SIZE` | `ZESTE_BODY_LIMIT`, and a route's own `body_limit = "2 GiB"` | [Limits](limits.md#a-body-larger-than-most) |
| `django.core.signing` in a download view; django-storages' presigned URLs | `storage.signed_url(key, name, attachment, ttl)`: a link that works without credentials until it expires | [Files](files.md#signed-links) |
| `StreamingHttpResponse` of a CSV (`djangorestframework-csv` on a large list) | a CSV export, streamed | [Exports](exports.md#streamed) |
| Channels' groups, django-eventstream, a `text/event-stream` response | the events plugin, `#[action(GET, sse)]`; event types an enum `#[derive(SseEvents)]`, `Last-Event-ID` an argument `last: LastEventId` | [Events](events.md) |
| `ImageField`, easy-thumbnails | the images plugin | [Images](images.md) |
| the cache framework, `cache_page` | the cache plugin, with `ETag`s | [Cache](cache.md) |
| `LOGGING` | `tracing`, `RUST_LOG`, `ZESTE_LOG=json` | [Logging](logging.md) |
| django-cors-headers | the CORS settings | [CORS](cors.md) |
| django-prometheus | the metrics plugin | [Metrics](metrics.md) |

## What is not there

Some things a Django developer expects do not exist, on purpose or not
yet:

- **No admin.** zeste serves APIs only.
- **No form classes.** Pages are rendered with askama; a form that
  writes a model is read by the model's input, the API's
  ([Forms and writes](pages/forms.md)), another by the handler
  ([Forms](pages/pages-and-forms.md#forms)); a
  browser signs in with cookies ([Signing in](signing-in.md#cookies)); a
  front end may also be a separate client.
- **No migrating backwards, no squashing.** Migrations go forward; a
  mistake is fixed by a new migration.

## Differences of spirit

- **Errors at compile time.** A misspelt field, a relation followed the
  wrong way, a rule naming an action that does not exist: the compiler
  refuses them, where Django would fail at run time, or silently do
  nothing.
- **Nothing implicit.** No reverse relation is guessed, no manager
  filters behind your back, no signal runs code from far away. What a
  write does is in its hook, or in the behaviours listed on the model.
- **No N+1 by construction.** Nested objects and computed values are
  loaded for a whole page at a time. A list reads only the columns of the
  fields it sends.
- **Pages that never overlap.** Every ordering ends with the primary key.
- **SQL you can read.** Migrations are plain SQL files, and queries are
  built from typed paths that turn into predictable SQL.
