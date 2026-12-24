"""Ways through mazes; see docs/mazes.md."""

STEPS = [("D", 0, 1), ("L", -1, 0), ("R", 1, 0), ("U", 0, -1)]
KEYS = "abcdefghi"


def shortest(maze):
    places = {(x, y): c for y, line in enumerate(maze.split("\n")) for x, c in enumerate(line)}
    if set(places.values()) - set("#. SE123456789" + KEYS):
        raise ValueError("the maze has an unknown character")
    ends = [[place for place, c in places.items() if c == wanted] for wanted in "SE"]
    if any(len(found) != 1 for found in ends):
        raise ValueError("there must be one S and one E")
    [start], [end] = ends
    states = [(start, frozenset(), "")]
    seen = {(start, frozenset())}
    while states:
        after = []
        # The states are in the order of their ways, so the first one wins.
        for (x, y), keys, way in states:
            if (x, y) == end:
                return way
            for name, i, j in STEPS:
                place = x + i, y + j
                c = places.get(place, "#")
                if c == "#" or c in "123456789" and KEYS[int(c) - 1] not in keys:
                    continue
                having = keys | {c} if c in KEYS else keys
                if (place, having) not in seen:
                    seen.add((place, having))
                    after.append((place, having, way + name))
        states = after
    return None
