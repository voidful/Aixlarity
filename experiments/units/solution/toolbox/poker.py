"""Hands of five cards; see docs/poker.md."""

from collections import Counter

RANKS = "23456789TJQKA"
NAMES = [
    "high card", "pair", "two pairs", "three of a kind", "straight", "flush", "full house",
    "four of a kind", "straight flush",
]
GROUPS = {(4, 1): 7, (3, 2): 6, (3, 1, 1): 3, (2, 2, 1): 2, (2, 1, 1, 1): 1}


def _strength(hand):
    cards = hand.split()
    if len(cards) != 5 or len(set(cards)) != 5:
        raise ValueError(f"{hand!r} is no hand")
    if any(len(card) != 2 or card[0] not in RANKS or card[1] not in "CDHS" for card in cards):
        raise ValueError(f"{hand!r} has a card that does not exist")
    counts = Counter(RANKS.index(card[0]) for card in cards)
    ranks = sorted(counts, key=lambda rank: (counts[rank], rank), reverse=True)
    kind = GROUPS.get(tuple(counts[rank] for rank in ranks), 0)
    if ranks == [12, 3, 2, 1, 0]:
        ranks = [3, 2, 1, 0, -1]
    straight = len(ranks) == 5 and ranks[0] - ranks[4] == 4
    flush = len({card[1] for card in cards}) == 1
    if straight or flush:
        kind = 8 if straight and flush else 5 if flush else 4
    return kind, ranks


def name(hand):
    return NAMES[_strength(hand)[0]]


def best(hands):
    if not hands:
        raise ValueError("no hands")
    strengths = [_strength(hand) for hand in hands]
    return [hand for hand, strength in zip(hands, strengths) if strength == max(strengths)]
