-- zeste migration: timetable 0002_time_and_interval

-- add timetable_stop.dwell
ALTER TABLE "timetable_stop" ADD COLUMN "dwell" interval;
