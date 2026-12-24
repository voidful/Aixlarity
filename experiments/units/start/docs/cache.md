# cache

`Cache(size, seconds, clock=time.monotonic)` keeps values for a while.

- `put(key, value)` stores a value, `get(key, default=None)` returns it.
- A value is gone as soon as `seconds` have passed since it was put. Reading it does not
  make it last longer; putting it again does.
- There are never more than `size` values. If one too many is put, those that are out of
  time go first. If that is not enough, the one goes that was not read or put for the
  longest time.
- `len(cache)` counts the values that are not out of time. `key in cache` does not count
  as reading.
- `forget(key)` removes a value and does nothing if there is none.
- `clock` is a function that returns the time in seconds.
- `ValueError` if `size` is less than 1 or `seconds` is not more than 0.
