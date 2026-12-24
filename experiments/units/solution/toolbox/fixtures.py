"""Who plays whom; see docs/fixtures.md."""


def fixtures(teams):
    if len(teams) < 2 or len(set(teams)) != len(teams):
        raise ValueError("at least two different teams are needed")
    places = list(teams) + [None] * (len(teams) % 2)
    count = len(places)
    rounds = []
    for number in range(count - 1):
        # The last one stands still, the others move around it.
        pairs = [(places[number], places[-1])] if number % 2 == 0 else [(places[-1], places[number])]
        for i in range(1, count // 2):
            a = places[(number + i) % (count - 1)]
            b = places[(number - i) % (count - 1)]
            pairs.append((a, b) if i % 2 else (b, a))
        rounds.append([pair for pair in pairs if None not in pair])
    return rounds


def twice(teams):
    first = fixtures(teams)
    return first + [[(away, home) for home, away in pairs] for pairs in first]
