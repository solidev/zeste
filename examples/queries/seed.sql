-- A little railway and its library: what the tests read.
INSERT INTO railway_region (id, name, parent_id) VALUES
    (1, 'France', NULL), (2, 'Bretagne', 1), (3, 'Finistère', 2), (4, 'Normandie', 1);

INSERT INTO railway_station (id, code, name, city, platforms, region_id, facilities) VALUES
    (1, 'BRE', 'Brest', 'Brest', 6, 2, '{"bicycles": 40, "wifi": true}'),
    (2, 'REN', 'Rennes', 'Rennes', 10, 2, '{}'),
    (3, 'REP', 'Rennes Pontchaillou', 'Rennes', 2, 2, '{}'),
    (4, 'GRA', 'Granville', 'Granville', 3, 4, '{}');

INSERT INTO railway_train (id, number) VALUES (1, '8601'), (2, '8602');
INSERT INTO railway_wagon (id, train_id, kind, capacity) VALUES
    (1, 1, 'seats', 60), (2, 1, 'sleeper', 40), (3, 1, 'restaurant', 24);

INSERT INTO railway_journey (id, code, train_id, origin_id, departs_at) VALUES
    (1, 'J100', 1, 1, '2026-12-01T08:00:00Z'), (2, 'J200', 1, 2, '2026-12-01T18:00:00Z'),
    (3, 'J300', 2, 1, '2026-12-02T08:00:00Z');
INSERT INTO railway_reservation (journey_id, seat, passenger) VALUES
    (1, 1, 'Ada'), (1, 2, 'Blaise'), (2, 1, 'Ada');

INSERT INTO auth_group (id, slug) VALUES (1, 'librarians');
INSERT INTO library_article (id, name, body) VALUES
    (1, 'Les trains de nuit', 'Un train de nuit relie Brest à Nice.'),
    (2, 'Les bus de nuit', 'Le bus remplace le train de nuit.'),
    (3, 'La  gare de Rénnes', 'Son histoire.');
INSERT INTO library_chunk (article_id, text, embedding) VALUES
    (1, 'Un train de nuit', '[1,0,0]'), (1, 'relie Brest à Nice', '[0,1,0]'),
    (2, 'Le bus remplace', '[0.9,0.1,0]');

-- The keys given above: the next ones follow.
SELECT setval(pg_get_serial_sequence(name, 'id'), 100)
FROM unnest(ARRAY[
    'railway_region', 'railway_station', 'railway_train', 'railway_wagon', 'railway_journey',
    'auth_group', 'library_article'
]) AS name;
