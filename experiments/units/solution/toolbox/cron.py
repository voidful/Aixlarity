"""The next time that fits a cron expression; see docs/cron.md."""

import re
from datetime import datetime, timedelta

LIMITS = [(0, 59), (0, 23), (1, 31), (1, 12), (0, 7)]


def _values(field, low, high):
    values = set()
    for item in field.split(","):
        found = re.fullmatch(r"(?:(\*)|([0-9]+)(?:-([0-9]+))?)(?:/([0-9]+))?", item)
        if not found:
            raise ValueError(f"{item!r} is not allowed")
        star, first, last, step = found.groups()
        if step is not None and (int(step) == 0 or not (star or last)):
            raise ValueError(f"{item!r} is not allowed")
        start = low if star else int(first)
        end = high if star else int(last or first)
        if not low <= start <= end <= high:
            raise ValueError(f"{item!r} is out of range")
        values.update(range(start, end + 1, int(step or 1)))
    return values


def next_after(expression, moment):
    fields = expression.split()
    if len(fields) != 5:
        raise ValueError("five fields are needed")
    sets = [_values(field, *limits) for field, limits in zip(fields, LIMITS)]
    minutes, hours, days, months, weekdays = sets
    weekdays = {day % 7 for day in weekdays}
    either = not fields[2].startswith("*") and not fields[4].startswith("*")
    day = moment.replace(hour=0, minute=0, second=0, microsecond=0)
    times = [(hour, minute) for hour in sorted(hours) for minute in sorted(minutes)]
    for _ in range(8 * 366):
        by_date = day.day in days
        by_weekday = day.isoweekday() % 7 in weekdays
        fits = (by_date or by_weekday) if either else (by_date and by_weekday)
        if fits and day.month in months:
            for hour, minute in times:
                found = day.replace(hour=hour, minute=minute)
                if found > moment:
                    return found
        day += timedelta(days=1)
    raise ValueError(f"nothing fits {expression!r}")
