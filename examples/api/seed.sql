-- A little railway: what the tests read, and what `psql -f` puts in a
-- database one tries the example on.
INSERT INTO railway_region (id, name) VALUES (1, 'Bretagne'), (2, 'Normandie');

INSERT INTO railway_station (id, code, name, city, status, platforms, position, flags, region_id) VALUES
    (1, 'BRE', 'Brest', 'Brest', 'open', 6, 'POINT(-4.4797 48.3882)', '{wifi}', 1),
    (2, 'REN', 'Rennes', 'Rennes', 'open', 10, 'POINT(-1.6724 48.1035)', '{wifi,bikes}', 1),
    (3, 'KER', 'Kerhuon', 'Le Relecq-Kerhuon', 'open', 1, NULL, '{}', 1),
    (4, 'GRA', 'Granville', 'Granville', 'closed', 3, NULL, '{}', 2);

INSERT INTO railway_note (station_id, text) VALUES (3, 'No ticket office.');

INSERT INTO railway_train (id, number, kind, station_id) VALUES
    (1, '8601', 'passenger', 1), (2, '4402', 'parcels', 2);
INSERT INTO railway_wagon (train_id, position, seats) VALUES (1, 1, 60), (1, 2, 48);

INSERT INTO railway_journey (id, code, train_id, origin_id, destination_id, departs_at) VALUES
    (1, 'J100', 1, 1, 2, now() + interval '1 hour'),
    (2, 'J200', 1, 2, 1, now() + interval '5 hours');
INSERT INTO railway_delay (journey_id, minutes) VALUES (1, 4), (1, 12);

INSERT INTO auth_group (slug) VALUES ('drivers'), ('controllers');

-- The keys given above: the next ones follow.
SELECT setval(pg_get_serial_sequence(name, 'id'), 100)
FROM unnest(ARRAY['railway_region', 'railway_station', 'railway_train', 'railway_journey']) AS name;
