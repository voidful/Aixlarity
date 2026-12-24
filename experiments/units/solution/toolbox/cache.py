"""Values for a while; see docs/cache.md."""

import time


class Cache:
    def __init__(self, size, seconds, clock=time.monotonic):
        if size < 1 or seconds <= 0:
            raise ValueError("a cache needs room and time")
        self._size, self._seconds, self._clock = size, seconds, clock
        self._values = {}  # The key that was used last comes last.

    def _is_fresh(self, key):
        return key in self._values and self._clock() < self._values[key][1]

    def _clean(self):
        for key in [key for key in self._values if not self._is_fresh(key)]:
            del self._values[key]

    def put(self, key, value):
        self._values.pop(key, None)
        if len(self._values) >= self._size:
            self._clean()
        if len(self._values) >= self._size:
            del self._values[next(iter(self._values))]
        self._values[key] = (value, self._clock() + self._seconds)

    def get(self, key, default=None):
        if not self._is_fresh(key):
            return default
        self._values[key] = self._values.pop(key)
        return self._values[key][0]

    def forget(self, key):
        self._values.pop(key, None)

    def __contains__(self, key):
        return self._is_fresh(key)

    def __len__(self):
        self._clean()
        return len(self._values)
