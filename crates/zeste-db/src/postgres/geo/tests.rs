use super::ewkb::{HAS_Z, WKB_POINT};
use super::point::parse_point;
use super::*;

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn ewkb_point_with_srid() {
    // What PostGIS sends for a point of a real database.
    let point = parse_point(&bytes("0101000020e6100000003ca1d79fc4f6bf00d8800871af4740")).unwrap();
    assert_eq!(
        (point.lng, point.lat),
        (-1.4230039999999917, 47.37063699999999)
    );
}

#[test]
fn plain_and_big_endian_points() {
    // No SRID, little endian: POINT(1 2).
    let plain = parse_point(&bytes("0101000000000000000000f03f0000000000000040")).unwrap();
    assert_eq!((plain.lng, plain.lat), (1.0, 2.0));
    // Big endian: POINT(1 2).
    let big = parse_point(&bytes("00000000013ff00000000000004000000000000000")).unwrap();
    assert_eq!((big.lng, big.lat), (1.0, 2.0));
}

#[test]
fn other_geometries_are_refused() {
    // A line string, and a truncated point.
    assert!(parse_point(&bytes("010200000000000000")).is_err());
    assert!(parse_point(&bytes("0101000000000000000000f03f")).is_err());
    assert!(parse_point(&[]).is_err());
}

#[test]
fn features_as_rest_framework_gis_writes_them() {
    let layer = FeatureCollection::new(vec![
        Feature::new(
            12,
            Some(Point {
                lng: 2.35,
                lat: 48.85,
            }),
        )
        .with("name", "Paris"),
        Feature::new(13, None::<Point>),
    ]);
    assert_eq!(
        serde_json::to_string(&layer).unwrap(),
        r#"{"type":"FeatureCollection","features":[{"id":12,"type":"Feature","geometry":{"type":"Point","coordinates":[2.35,48.85]},"properties":{"name":"Paris"}},{"id":13,"type":"Feature","geometry":null,"properties":{}}]}"#
    );
}

#[test]
fn geometries_through_ewkb_and_geojson() {
    let square = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.0, 0.0]];
    let shapes = [
        Geometry::Point([2.35, 48.85]),
        Geometry::LineString(vec![[0.0, 0.0], [1.0, 1.0]]),
        Geometry::Polygon(vec![square.clone()]),
        Geometry::MultiPolygon(vec![vec![square.clone()], vec![square.clone()]]),
        Geometry::GeometryCollection(vec![
            Geometry::Point([1.0, 2.0]),
            Geometry::MultiPoint(vec![[1.0, 2.0], [3.0, 4.0]]),
        ]),
    ];
    for shape in shapes {
        assert_eq!(Geometry::from_ewkb(&shape.to_ewkb()).unwrap(), shape);
        let json = serde_json::to_value(&shape).unwrap();
        assert_eq!(serde_json::from_value::<Geometry>(json).unwrap(), shape);
    }
    assert_eq!(
        serde_json::to_value(Polygon(vec![square.clone()])).unwrap(),
        serde_json::json!({ "type": "Polygon", "coordinates": [[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.0, 0.0]]] })
    );
    // A point with Z, as PostGIS writes it: the Z is dropped.
    let mut z = vec![1];
    z.extend_from_slice(&(WKB_POINT | HAS_Z).to_le_bytes());
    for v in [1.0f64, 2.0, 3.0] {
        z.extend_from_slice(&v.to_le_bytes());
    }
    assert_eq!(
        Geometry::from_ewkb(&z).unwrap(),
        Geometry::Point([1.0, 2.0])
    );
}

#[test]
fn what_a_client_may_not_send() {
    let bad = [
        serde_json::json!({ "type": "Polygon", "coordinates": [[[0, 0], [1, 0], [1, 1]]] }),
        serde_json::json!({ "type": "Polygon", "coordinates": [[[0, 0], [1, 0], [1, 1], [0, 1]]] }),
        serde_json::json!({ "type": "Point", "coordinates": [200, 0] }),
        serde_json::json!({ "type": "Circle", "coordinates": [0, 0] }),
    ];
    for json in bad {
        assert!(
            serde_json::from_value::<Geometry>(json.clone()).is_err(),
            "{json}"
        );
    }
    assert!(
        serde_json::from_value::<Polygon>(
            serde_json::json!({ "type": "Point", "coordinates": [1, 2] })
        )
        .is_err()
    );
}

#[test]
fn a_point_sent_is_checked() {
    let point: Point = serde_json::from_str(r#"{"lng": 2.35, "lat": 48.85}"#).unwrap();
    assert_eq!(
        point,
        Point {
            lng: 2.35,
            lat: 48.85
        }
    );
    let error = serde_json::from_str::<Point>(r#"{"lng": 2.35, "lat": 91}"#).unwrap_err();
    assert!(
        error.to_string().starts_with(zeste_query::FOR_THE_CLIENT),
        "{error}"
    );
    assert!(serde_json::from_str::<Point>(r#"{"lng": -181, "lat": 0}"#).is_err());
    // A shape of another kind: said to the client.
    let error = serde_json::from_str::<MultiPolygon>(r#"{"type": "Point", "coordinates": [1, 2]}"#)
        .unwrap_err();
    assert!(
        error.to_string().starts_with(&format!(
            "{}not a multipolygon",
            zeste_query::FOR_THE_CLIENT
        )),
        "{error}"
    );
}
