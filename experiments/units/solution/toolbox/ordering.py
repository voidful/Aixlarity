"""What comes first; see docs/ordering.md."""

import heapq


class Circle(ValueError):
    def __init__(self, names):
        super().__init__(" needs ".join(names + names[:1]))
        self.names = names


def _circle(needs, left):
    name, seen = min(left), []
    while name not in seen:
        seen.append(name)
        name = min(need for need in needs[name] if need in left)
    names = seen[seen.index(name):]
    first = names.index(min(names))
    return names[first:] + names[:first]


def order(needs):
    needs = {name: set(others) for name, others in needs.items()}
    for others in list(needs.values()):
        for name in others:
            needs.setdefault(name, set())
    waiting = {name: len(others) for name, others in needs.items()}
    users = {name: [] for name in needs}
    for name, others in needs.items():
        for other in others:
            users[other].append(name)
    ready = [name for name, count in waiting.items() if count == 0]
    heapq.heapify(ready)
    result = []
    while ready:
        name = heapq.heappop(ready)
        result.append(name)
        for user in users[name]:
            waiting[user] -= 1
            if waiting[user] == 0:
                heapq.heappush(ready, user)
    if len(result) < len(needs):
        raise Circle(_circle(needs, set(needs) - set(result)))
    return result
