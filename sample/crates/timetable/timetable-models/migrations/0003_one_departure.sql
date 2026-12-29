-- zeste migration: timetable 0003_one_departure

-- unique index timetable_journey (train_id, departs_at) where status <> 'cancelled'
CREATE UNIQUE INDEX "timetable_journey_one_departure" ON "timetable_journey" ("train_id", "departs_at") WHERE status <> 'cancelled';
