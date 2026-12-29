# The deletion rules of a Django application, for zeste: what its database
# does not say (Django's keys are all `NO ACTION`; `on_delete` lives in
# Python).
#
# Read only. Run in the application's Django shell, from its project:
#
#     python manage.py shell < on_delete_rules.py
#     RULES_OUT=/path/rules.json uv run manage.py shell < on_delete_rules.py
#
# Writes `rules.json` (or $RULES_OUT): a list of
# [table, column, target table, target column, rule], one per concrete
# foreign key (one-to-one included), the m2m link tables included. The rule
# is the name of Django's function: CASCADE, SET_NULL, PROTECT, RESTRICT,
# DO_NOTHING, SET_DEFAULT, and set_on_delete for SET(..)...
#
# Used by `zeste inspect --apply plan.toml --rules rules.json` (the models'
# keys, `in_code`, and the foreign tables) and by the application's
# `dbcheck --rules rules.json` (each key's rule compared). See zeste's book,
# chapter Django.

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
    # One key per line: the file is kept in the port's repository, and its
    # diff says which rules changed.
    out.write("[\n" + ",\n".join(json.dumps(rule) for rule in sorted(rules)) + "\n]\n")
print(len(rules), "keys:", dict(collections.Counter(rule[4] for rule in rules)), "->", path)
