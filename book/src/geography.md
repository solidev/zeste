# Geography

zeste reads and writes PostGIS columns: points, polygons and any other
geometry. Queries can filter and order by distance, test whether a shape
holds a point, and measure areas. An API can answer GeoJSON for a map.

This is what GeoDjango (`django.contrib.gis`) and
`djangorestframework-gis` do for a Django application. zeste covers the
common part of it: geographic coordinates in WGS 84 (SRID 4326), stored as
`geography`, with distances in metres.

The types are in [`zeste::db::geo`]. The path methods come with the
[query layer](queries/index.md).

## Setting up the database

The database needs the `postgis` extension. The domain whose models have
geographic columns asks for it in its migrations:

```rust
// sample/crates/network/network-models/src/lib.rs
pub fn migrations() -> zeste::migrations::Domain {
    zeste::migrations::domain!("network", schema()).extension("postgis")
}
```

The migrations then create the extension before the tables
([Migrations](migrations.md)).

## Geographic columns {#the-columns}

A geographic column is a field of one of the `zeste::db::geo` types, with
its SQL type given by `sql`. zeste cannot choose the SQL type by itself: a
point can be a `geography` or a `geometry`.

```rust
// sample/crates/network/network-models/src/station.rs, region.rs
pub struct Station {
    // …
    /// Where it is: a PostGIS point.
    #[column(sql = "geography(Point,4326)")]
    pub position: Option<zeste::db::geo::Point>,
}

pub struct Region {
    // …
    /// Its outline: a PostGIS multipolygon, GeoJSON in the API.
    #[column(sql = "geography(MultiPolygon,4326)")]
    pub shape: Option<zeste::db::geo::MultiPolygon>,
}
```

Use `geography`, as here. The query methods below compute on a
`geography`, in metres, on the spheroid. This is GeoDjango's
`PointField(geography=True)`.

### A GiST index, by default {#index}

**Every geographic column has a GiST index**, as GeoDjango's
`spatial_index=True` makes one: the migration writes
`CREATE INDEX "network_station_position_idx" ON "network_station" USING
gist ("position")`, named as zeste names an index (`<table>_<column>_idx`).
Every query below that compares a column with a point, a shape or a box
is served by it.

- `#[column(sql = "geography(Point,4326)", spatial_index = false)]`: no
  index (a column only read, never searched; GeoDjango's
  `spatial_index=False`). On another column than a `geography` or a
  `geometry`, `spatial_index` does not compile.
- An index the model declares on the column replaces the default:
  `#[index(gist(position), name = "a_name_of_its_own")]`, or written by
  hand, `#[index(name = "…", sql = "USING gist (position)")]` (what `zeste
  inspect` writes for a database Django made: its index keeps its name).


There is a type for each kind of value:

| Type | Holds | In JSON |
| --- | --- | --- |
| [`Point`](api:zeste::db::geo::Point) | a point | `{"lng": 2.3212, "lat": 48.8412}` |
| [`Polygon`](api:zeste::db::geo::Polygon) | a polygon | GeoJSON: `{"type": "Polygon", "coordinates": [[[2.2, 48.8], …]]}` |
| [`MultiPolygon`](api:zeste::db::geo::MultiPolygon) | a multipolygon | GeoJSON: `{"type": "MultiPolygon", "coordinates": [[[[2.2, 48.8], …]]]}` |
| [`Geometry`](api:zeste::db::geo::Geometry) | any geometry: points, lines, polygons, their multiples, collections | any GeoJSON geometry |
| [`Shape`](api:zeste::db::geo::Shape) | any PostGIS value, kept byte for byte | its EWKB, in hexadecimal |

A `Point` is sent as an object with `lng` and `lat`, which is easier to
read in an API than GeoJSON's `[lng, lat]`. The shapes are sent as GeoJSON
geometries. `Shape` is for a value that must come back exactly as it was
read, whatever it holds.

### How values are read and written

zeste reads the values as PostGIS sends them, in EWKB (or ISO WKB), from a
`geography` or a `geometry` column. A third and a fourth coordinate (Z and
M) are read and dropped. Values are written with the SRID 4326.

### What a client may send

A shape that a client sends is checked before the database sees it:

- every longitude is between -180 and 180, every latitude between -90 and
  90;
- a line has two positions or more;
- a ring of a polygon has four positions or more, and is closed (its last
  position is its first).

A wrong shape is the field's error, and says what is wrong:

```text
PATCH /regions/2
```

```json
{"shape": ["A ring has four positions or more, its last one its first."]}
```

A value that is not a GeoJSON geometry is refused in the same way, and
so is a geometry of another kind than the field's (a polygon sent to a
`MultiPolygon` field): "Not a multipolygon: a Polygon.".

A `Point` sent as `{"lng": …, "lat": …}` is checked the same way: a
longitude out of [-180, 180] or a latitude out of [-90, 90] is the
field's error, "[2.35, 91] is not a longitude and a latitude.".

## Querying by distance and by shape {#queries}

A path to a geographic column has methods that give conditions and
values. A station near a point is the most common case:

```rust
// sample/crates/network/network-api/src/stations/filters.rs
/// `near=lng,lat,km`; a value that is not three numbers matches nothing.
pub fn near(q: Query<Station>, value: &str) -> Query<Station> {
    let numbers: Vec<f64> = value
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    match numbers.as_slice() {
        [lng, lat, km] => q.filter(Station::position().within_meters(*lng, *lat, km * 1000.0)),
        _ => q.filter(Station::id().eq(StationId::new(-1))),
    }
}
```

This is the method of a [filter](filters.md), so a client asks for it in
the query string:

```text
GET /stations?near=2.3212,48.8412,400
```

The answer has the stations at most 400 km from the point. In the
sample's tests, where Paris Montparnasse and Rennes are given a position,
these are the two stations it lists. A row without a position does not
match.

`within_meters` is GeoDjango's `dwithin` lookup. It is written with
PostGIS's `ST_DWithin`, which the column's [GiST index](#index) serves.

### The methods

| Method | What it gives | GeoDjango |
| --- | --- | --- |
| `within_meters(lng, lat, m)` | a condition: at most `m` metres from the point | `dwithin`, `distance_lte` |
| `distance_to(lng, lat)` | a value: the distance to the point, in metres | `Distance("position", point)` |
| `within_meters_of(other, m)` | a condition: at most `m` metres from another column | `dwithin` with an `F()` |
| `distance(other)` | a value: the distance to another column, in metres | `Distance("a", "b")` |
| `covers(lng, lat)` | a condition: the shape holds the point | `covers`, `contains` |
| `intersects(other)` | a condition: they share a point | `intersects` |
| `within(other)` | a condition: it lies inside the other, its boundary included | `within`, `coveredby` |
| `contains(other)` | a condition: it holds the other, its boundary included | `contains`, `covers` |
| `area()` | a value: the shape's area, in square metres (0 for a point or a line) | `Area("shape")` |
| `centroid()` | a value: the shape's centroid, as a point | `Centroid("shape")` |
| `is_point(lng, lat)` | a condition: the point is exactly this one | `position=point` |

A value (a distance, an area) is null when a column is null. It is an
expression like any other: it is selected, compared, and ordered by.

```rust
// Stations by distance from a point, the nearest first.
Query::<Station>::new()
    .filter(Station::position().is_not_null())
    .order_by([Station::position().distance_to(2.3212, 48.8412).asc()])
```

### Between two columns

The other column can be reached through relations, so the length of a
journey, from its origin to its destination as the crow flies, is one
expression. A serializer sends it when it is asked for:

```rust
// sample/crates/timetable/timetable-api/src/journeys/serializers.rs
/// From its origin to its destination as the crow flies, in metres.
#[annotated(
    expr = Journey::origin().position().distance(Journey::destination().position()),
    on_request
)]
pub distance: Option<Option<f64>>,
```

A filter on it is just as short:

```rust
// sample/crates/timetable/timetable-api/src/journeys/filters.rs
/// `min_km`: origin and destination further apart than this.
pub fn longer_than(q: Query<Journey>, km: f64) -> Query<Journey> {
    q.filter(!Journey::origin().position().within_meters_of(Journey::destination().position(), km * 1000.0))
}
```

### Shapes that hold a point

A region whose outline holds a point:

```rust
// sample/crates/network/network-api/src/regions.rs
q.filter(Region::shape().covers(lng, lat))
```

The railway answers it as `GET /regions?covers=lng,lat`, and sends each
region's `area` when it is asked for
(`#[annotated(expr = Region::shape().area(), on_request)]`).

### A shape against another {#shapes}

`intersects`, `within` and `contains` compare a column with **another
column**, **a shape given as a value**, **a box** or **a point**: anything
that is a [`GeoOperand`](api:zeste::db::geo::GeoOperand).

```rust
// crates/zeste/tests/spatial.rs
// A shape given as a value: a polygon a client drew.
Query::<Place>::new().filter(Place::position().within(square(2.0, 48.0, 0.5)))
// A box: the map's view.
let view = BBox::parse("2.0,48.0,3.0,49.0").unwrap();
Query::<Place>::new().filter(Place::position().intersects(view))
// A point.
Query::<Park>::new().filter(Park::outline().contains(Point { lng: 2.25, lat: 48.25 }))
// Another column, through a relation: a place inside its own park.
Query::<Place>::new().filter(Place::position().within(Place::park().outline()))
```

| Other | Sent as |
| --- | --- |
| a column, an expression of one (`Region::shape().centroid()`) | the column |
| a [`Point`](api:zeste::db::geo::Point), [`Polygon`](api:zeste::db::geo::Polygon), [`MultiPolygon`](api:zeste::db::geo::MultiPolygon), [`Geometry`](api:zeste::db::geo::Geometry), [`Shape`](api:zeste::db::geo::Shape) | a parameter, EWKB with the SRID 4326: `CAST(ST_GeomFromEWKB($1) AS geography)` |
| a [`BBox`](api:zeste::db::geo::BBox) | `CAST(ST_MakeEnvelope(…, 4326) AS geography)` |

[`BBox::parse("min_lng,min_lat,max_lng,max_lat")`](api:zeste::db::geo::BBox::parse)
reads a box from a query string, as django-rest-framework-gis's
`in_bbox` does: four numbers in range, the minimums below the
maximums, else `None`. A filter of a list takes it:

```rust
/// `in_bbox=min_lng,min_lat,max_lng,max_lat`: the stations in the map's
/// view; a box that does not parse matches nothing.
pub fn in_bbox(q: Query<Station>, value: &str) -> Query<Station> {
    match BBox::parse(value) {
        Some(view) => q.filter(Station::position().intersects(view)),
        None => q.filter(Station::id().eq(StationId::new(-1))),
    }
}
```

**On a geography**, PostGIS has `ST_Intersects`, `ST_Covers` and
`ST_CoveredBy`, not `ST_Within` nor `ST_Contains` (a geometry's): so
`within` is "covered by" and `contains` is "covers", the boundary
included. A point on a park's edge is within the park. The edges of a
geography are arcs of great circles, not lines of constant latitude: a
box spanning many degrees bends a little; a map's view is small enough
for it not to matter.

## A centroid, and an exact point {#a-centroid-the-same-point}

`shape.centroid()` is a shape's centroid, as a point. It is GEOS's
centroid (Django's `poly.centroid`), computed on the coordinates. Its
type is the point type of the column it is written to, so it fits in an
update:

```rust
// a model with a polygon `shape` and a point `position`
db.execute(&Update::<Town>::new()
    .set(Town::position(), Town::shape().centroid())
    .filter(Town::position().is_null()))
    .await?;
```

`position.is_point(lng, lat)` matches a row at that point exactly
(Django's `filter(position=point)`). A row without a point does not
match.

## Any geometry: `as_geometry()` {#as-geometry}

A column of one geographic type (a multipolygon kept as a
[`Shape`](api:zeste::db::geo::Shape), a polygon, a point) is read as any
GeoJSON geometry with `.as_geometry()`: the same SQL, only the Rust type
changes, a `Typed<Geometry, _>` of the column's nullity. It is a method
of the prelude's trait [`GeometryExt`](api:zeste::db::geo::GeometryExt),
on a path and on an expression:

```rust
#[derive(Debug, zeste::Row)]
#[row(of = StorageZone)]
pub struct ZoneOut {
    pub id: StorageZoneId,
    #[row(expr = StorageZone::geom().as_geometry())]
    pub geom: Geometry,
}

// the shapes of some communes, as GeoJSON geometries
let shapes: Vec<(Option<Geometry>,)> = db
    .rows(&Query::<Commune>::new().select((Commune::shape().as_geometry(),)))
    .await?;
```

## Other PostGIS functions

The methods above are the common ones. Another PostGIS function is written
in SQL where an operation needs it (`ST_ConcaveHull`, `ST_Union`), with
`db.query_sql` ([Queries](queries/raw-sql.md)). Inside
a typed query, [`zeste::query::func::call`] calls a function of one
argument, and [`zeste::query::Expr::Func`] takes any function with any
arguments.

## GeoJSON answers

A map wants a *layer*: a GeoJSON [`FeatureCollection`](api:zeste::db::geo::FeatureCollection), one feature per
object. [`zeste::db::geo::Feature`] and `FeatureCollection` write it, as
Django's `rest_framework_gis` does with its `GeoFeatureModelSerializer`:

- a feature has the object's `id` beside its `type`;
- its `geometry` is a `Point`, a `Polygon`, or any `Geometry`, as a
  GeoJSON geometry, or `null` when the object has none;
- its other values are in `properties`, added with `.with(name, value)`.

An [action](actions.md#an-action-over-the-list) answers it. The railway
maps the stations that the list would show:

```rust
// sample/crates/network/network-api/src/stations/views.rs
#[action(GET, cached)]
pub async fn geojson(ctx: &Ctx, params: &QueryParams) -> Result<FeatureCollection, ApiError> {
    let query = zeste::api::resource::list_query::<StationResource>(ctx, (), params)?;
    let query = query.select((Station::id(), Station::name(), Station::status(), Station::position()));
    let rows = ctx.db.rows(&query).await?; // (StationId, String, String, Option<Point>)
    Ok(FeatureCollection::new(
        rows.into_iter()
            .map(|(id, name, status, position)| {
                Feature::new(id, position).with("name", name).with("status", status)
            })
            .collect(),
    ))
}
```

```text
GET /stations/geojson?status=open
```

The answer has this shape (a station without a position has
`"geometry": null`):

```json
{"type": "FeatureCollection", "features": [
  {"id": 1, "type": "Feature",
   "geometry": {"type": "Point", "coordinates": [2.3212, 48.8412]},
   "properties": {"name": "Paris Montparnasse", "status": "open"}},
  …
]}
```

In a feature, a point is a GeoJSON geometry, `[lng, lat]`, and not the
`{"lng", "lat"}` object of an ordinary answer: this is what map libraries
read.

To put two layers in one answer, chain them:
`stations.chain(depots)` is a collection with the features of both.

## What is not handled yet {#not-yet}

- A list answered as a GeoJSON feature collection by the list itself
  (`?format=geojson`) will come with the [exports](exports.md). Until
  then, write an action, as above.
- Geometries in another SRID than 4326, rasters and topologies are not
  handled.
- GeoDjango's other lookups (`overlaps`, `touches`, `crosses`,
  `disjoint`, `relate`…; on a geography PostGIS has none of them) and
  functions have no method: write them in SQL.

## Reference

### Types of `zeste::db::geo`

| Type | Column | JSON in and out |
| --- | --- | --- |
| [`Point { lng, lat }`](api:zeste::db::geo::Point) | `geography(Point,4326)`, or a `geometry` point | `{"lng": …, "lat": …}` |
| [`Polygon`](api:zeste::db::geo::Polygon) | `geography(Polygon,4326)` | a GeoJSON `Polygon` |
| [`MultiPolygon`](api:zeste::db::geo::MultiPolygon) | `geography(MultiPolygon,4326)` | a GeoJSON `MultiPolygon` |
| [`Geometry`](api:zeste::db::geo::Geometry) | any `geography` or `geometry` | any GeoJSON geometry |
| [`Shape`](api:zeste::db::geo::Shape) | any PostGIS value | its EWKB in hexadecimal |
| [`BBox`](api:zeste::db::geo::BBox) | (a query's box) | `"min_lng,min_lat,max_lng,max_lat"` read by `BBox::parse` |
| [`Feature`](api:zeste::db::geo::Feature) | (an answer) | a GeoJSON `Feature` |
| [`FeatureCollection`](api:zeste::db::geo::FeatureCollection) | (an answer) | a GeoJSON `FeatureCollection` |

`Position` is `[f64; 2]`, a longitude and a latitude, in GeoJSON's order.

### Path methods

| Method | On | SQL |
| --- | --- | --- |
| [`within_meters(lng, lat, m)`](api:zeste::query::Path::within_meters) | any geographic column | `ST_DWithin(col, point, m)` |
| [`distance_to(lng, lat)`](api:zeste::query::Path::distance_to) | any geographic column | `ST_Distance(col, point)` |
| [`within_meters_of(other, m)`](api:zeste::query::Path::within_meters_of) | any geographic column | `ST_DWithin(col, other, m)` |
| [`distance(other)`](api:zeste::query::Path::distance) | any geographic column | `ST_Distance(col, other)` |
| [`covers(lng, lat)`](api:zeste::query::Path::covers) | any geographic column | `ST_Covers(col, point)` |
| [`intersects(other)`](api:zeste::query::Path::intersects) | any geographic column | `ST_Intersects(col, other)` |
| [`within(other)`](api:zeste::query::Path::within) | any geographic column | `ST_CoveredBy(col, other)` |
| [`contains(other)`](api:zeste::query::Path::contains) | any geographic column | `ST_Covers(col, other)` |
| [`area()`](api:zeste::query::Path::area) | any geographic column | `ST_Area(col)` |
| [`centroid()`](api:zeste::query::Path::centroid) | any geographic column | `ST_Centroid(col::geometry)::geography` |
| [`is_point(lng, lat)`](api:zeste::query::Path::is_point) | a point column | `ST_Equals(col::geometry, point::geometry)` |
| [`as_geometry()`](api:zeste::db::geo::GeometryExt::as_geometry) | any geographic column or expression | the same: read as a [`Geometry`](api:zeste::db::geo::Geometry) |

The point `(lng, lat)` is sent as `ST_GeogFromText('SRID=4326;POINT(lng lat)')`.
