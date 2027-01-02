-- A little library: what the tests read, and what one tries the site on.
INSERT INTO library_category (id, slug, name) VALUES (1, 'romans', 'Romans'), (2, 'voyages', 'Voyages');

INSERT INTO library_book (title, slug, year, category_id) VALUES
    ('Vingt mille lieues sous les mers', 'vingt-mille-lieues', 1870, 1),
    ('L''Éducation sentimentale', 'education-sentimentale', 1869, 1),
    ('Voyage autour du monde', 'voyage-autour-du-monde', 1771, 2);

INSERT INTO library_article (title_fr, title_en, slug_fr, slug_en, body_fr, body_en, tables) VALUES
    ('Ouvert le dimanche', 'Open on Sundays', 'ouvert-le-dimanche', 'open-on-sundays',
     'Dès janvier.', 'From January.',
     '{"1": {"head": 1, "columns": [{}, {"align": "right"}, {"align": "right"}], "rows": [
         [{"fr": "Jour", "en": "Day"}, {"fr": "Horaires", "en": "Opening hours"}, ""],
         [{"fr": "Samedi", "en": "Saturday"}, "9:00", "18:00"],
         [{"fr": "Dimanche", "en": "Sunday"}, "10:00", "< 13:00"],
         [{"fr": "Plan", "en": "Map"}, "https://library.example/map", ""]],
       "merges": [{"row": 0, "col": 1, "rows": 1, "cols": 2},
                  {"row": 3, "col": 1, "rows": 1, "cols": 2}]}}');
