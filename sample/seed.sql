-- A small railway, for the tests and for trying the API by hand:
--
--   cargo run -p sample --bin migrate -- migrate $DATABASE_URL
--   psql $DATABASE_URL -f sample/seed.sql
--
-- Tokens: root-token (superuser), staff-token (staff), alice-token,
-- bob-token, carol-token.

INSERT INTO network_region (id, name, parent_id) VALUES
    (1, 'France',    NULL),
    (2, 'Bretagne',  1),
    (3, 'Finistère', 2),
    (4, 'Occitanie', 1),
    (5, 'Italia',    NULL);

INSERT INTO accounts_group (id, slug) VALUES (1, 'drivers'), (2, 'shippers');

-- Stations first without their manager, users without their home station:
-- each points to the other.
INSERT INTO network_station (id, code, name, city, status, platforms, services, opened, region_id) VALUES
    (1, 'PAR', 'Paris Montparnasse', 'Paris',    'open',   28, '{wifi,lift,bikes}', '1840-09-10', 1),
    (2, 'REN', 'Rennes',             'Rennes',   'open',   10, '{wifi,lift}',       '1857-04-26', 2),
    (3, 'BRE', 'Brest',              'Brest',    'open',    6, '{wifi}',            NULL,         3),
    (4, 'QUI', 'Quimper',            'Quimper',  'closed',  4, '{}',                NULL,         3),
    (5, 'TLS', 'Toulouse Matabiau',  'Toulouse', 'open',   13, '{wifi,bikes}',      NULL,         4),
    (6, 'MIL', 'Milano Centrale',    'Milano',   'open',   24, '{lift}',            '1931-07-01', 5);

INSERT INTO accounts_user (id, username, is_superuser, is_staff, token, home_station_id) VALUES
    (1, 'root',  true,  true,  'root-token',  NULL),
    (2, 'sam',   false, true,  'staff-token', 1),
    (3, 'alice', false, false, 'alice-token', 2),
    (4, 'bob',   false, false, 'bob-token',   3),
    (5, 'carol', false, false, 'carol-token', NULL);
INSERT INTO accounts_user_groups (user_id, group_id) VALUES (4, 1), (3, 2), (4, 2);
UPDATE accounts_user SET email = username || '@railway.example' WHERE id IN (3, 4);

UPDATE network_station SET manager_id = 2 WHERE id IN (1, 2);
-- A time of day: when the doors open.
UPDATE network_station SET opens_at = '05:30' WHERE id IN (1, 2);
UPDATE network_station SET opens_at = '06:15:30' WHERE id = 6;
-- A typed JSON column: what each offers.
UPDATE network_station SET facilities = '{"bike_places": 120, "languages": ["fr", "en"], "step_free": true}' WHERE id = 1;
UPDATE network_station SET facilities = '{"bike_places": 40, "languages": ["fr", "br"]}' WHERE id = 2;
UPDATE network_station SET facilities = '{"languages": ["it", "en"], "step_free": false}' WHERE id = 6;

INSERT INTO fleet_train (id, number, name, kind, status, depot_id) VALUES
    (1, 'TGV8601', 'Atlantique',  'passenger', 'active',      1),
    (2, 'FRET42',  'Armor Fret',  'freight',   'active',      2),
    (3, 'TER77',   'Cornouaille', 'passenger', 'maintenance', 3);
INSERT INTO fleet_wagon (id, train_id, position, kind, capacity) VALUES
    (1, 1, 1, 'seats',   4),
    (2, 1, 2, 'seats',   2),
    (3, 1, 3, 'sleeper', 2),
    (4, 2, 1, 'freight', 1000),
    (5, 2, 2, 'freight', 500),
    (6, 3, 1, 'seats',   50);
INSERT INTO fleet_driver (id, name, licence, user_id) VALUES
    (1, 'Dana Driver', 'D-001', 4),
    (2, 'Eli Engine',  'D-002', NULL);

INSERT INTO timetable_journey (id, code, status, train_id, driver_id, origin_id, destination_id, departs_at, arrives_at) VALUES
    (1, 'J100', 'planned',   1, 1,    1, 3, '2030-05-01 08:00+00', '2030-05-01 12:00+00'),
    (2, 'J200', 'planned',   2, 2,    2, 5, '2030-05-01 22:00+00', '2030-05-02 08:00+00'),
    (3, 'J300', 'arrived',   1, 1,    3, 1, '2030-04-01 14:00+00', '2030-04-01 18:00+00'),
    (4, 'J400', 'cancelled', 3, NULL, 1, 6, '2030-05-02 09:00+00', '2030-05-02 18:00+00');
INSERT INTO timetable_stop (id, journey_id, station_id, rank, arrives_at, dwell) VALUES
    (1, 1, 2, 1, '2030-05-01 10:00+00', '00:02:00'),
    (2, 2, 1, 1, '2030-05-02 02:00+00', '00:15:30'),
    (3, 3, 2, 1, '2030-04-01 16:00+00', NULL);

-- Passengers and reservations are keyed by UUIDs: written here as
-- 00000000-0000-7000-8000-00000000010N (passenger N) and …-00000000020N
-- (reservation N), before any zeste makes (version 7, by time).
INSERT INTO booking_passenger (id, name, email, user_id) VALUES
    ('00000000-0000-7000-8000-000000000101', 'Alice Arrow', 'alice@example.org', 3),
    ('00000000-0000-7000-8000-000000000102', 'Bob Buffer',  'bob@example.org',   4),
    ('00000000-0000-7000-8000-000000000103', 'Zoé Zed',     NULL,                NULL);
INSERT INTO booking_goods (id, description, weight_kg, fragile) VALUES
    (1, 'Crates of cider', 400, false),
    (2, 'A piano',         300, true),
    (3, 'Anvils',          700, false);
INSERT INTO booking_reservation (id, code, status, journey_id, wagon_id, passenger_id, goods_id, seat, booked_by_id, created) VALUES
    ('00000000-0000-7000-8000-000000000201', 'R0001', 'booked',    1, 1, '00000000-0000-7000-8000-000000000101', NULL, 1,    3, '2030-01-01 10:00+00'),
    ('00000000-0000-7000-8000-000000000202', 'R0002', 'booked',    1, 1, '00000000-0000-7000-8000-000000000103', NULL, 2,    3, '2030-01-01 10:05+00'),
    ('00000000-0000-7000-8000-000000000203', 'R0003', 'cancelled', 1, 2, '00000000-0000-7000-8000-000000000102', NULL, 1,    4, '2030-01-02 09:00+00'),
    ('00000000-0000-7000-8000-000000000204', 'R0004', 'booked',    2, 4, NULL, 1,    NULL, 4, '2030-01-03 09:00+00'),
    ('00000000-0000-7000-8000-000000000205', 'R0005', 'booked',    1, 3, '00000000-0000-7000-8000-000000000102', NULL, 1,    4, '2030-01-04 09:00+00');
-- What the ticket machine signed: bytes, sent in base64 ("AP8Q").
UPDATE booking_reservation SET signature = '\x00ff10' WHERE id = '00000000-0000-7000-8000-000000000202';

-- The rows above chose their keys: the next ones are given by the database.
SELECT setval(pg_get_serial_sequence(t, 'id'), 100) FROM unnest(ARRAY[
    'network_region', 'network_station', 'accounts_user', 'accounts_group',
    'fleet_train', 'fleet_wagon', 'fleet_driver', 'timetable_journey', 'timetable_stop',
    'booking_goods']) AS t;
