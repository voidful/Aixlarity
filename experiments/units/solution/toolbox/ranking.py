"""Places for results; see docs/ranking.md."""

MEDALS = {1: "gold", 2: "silver", 3: "bronze"}


def rank(scores, how="standard"):
    if how not in ("standard", "dense", "ordinal"):
        raise ValueError(f"unknown way {how!r}")
    places, before = {}, None
    for number, name in enumerate(sorted(scores, key=lambda name: (-scores[name], name)), start=1):
        if how != "ordinal" and before is not None and scores[name] == scores[before]:
            places[name] = places[before]
        elif how == "dense":
            places[name] = places[before] + 1 if before is not None else 1
        else:
            places[name] = number
        before = name
    return places


def medals(scores):
    return {name: MEDALS[place] for name, place in rank(scores).items() if place in MEDALS}
